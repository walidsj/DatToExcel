//! Pembacaan file DAT/TXT/CSV menjadi tabel sel teks.
//!
//! Isi file disimpan sekali dalam satu `String`; setiap sel hanya berupa
//! rentang (awal, akhir) di dalamnya, sehingga file besar dibaca cepat
//! tanpa alokasi per sel.

use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Separator {
    #[default]
    Auto,
    Pipe,
    Tab,
    Semicolon,
    Comma,
}

impl Separator {
    pub const ALL: [Self; 5] = [Self::Auto, Self::Pipe, Self::Tab, Self::Semicolon, Self::Comma];

    fn as_char(self) -> Option<char> {
        match self {
            Self::Auto => None,
            Self::Pipe => Some('|'),
            Self::Tab => Some('\t'),
            Self::Semicolon => Some(';'),
            Self::Comma => Some(','),
        }
    }

    pub fn from_char(delimiter: char) -> Option<Self> {
        match delimiter {
            '|' => Some(Self::Pipe),
            '\t' => Some(Self::Tab),
            ';' => Some(Self::Semicolon),
            ',' => Some(Self::Comma),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Otomatis",
            Self::Pipe => "Pipe (|)",
            Self::Tab => "Tab",
            Self::Semicolon => "Titik koma (;)",
            Self::Comma => "Koma (,)",
        }
    }
}

pub struct Table {
    text: String,
    /// Rentang byte setiap sel di `text`.
    spans: Vec<[u32; 2]>,
    /// Indeks sel pertama untuk setiap baris; panjang = jumlah baris + 1.
    row_starts: Vec<u32>,
    columns: usize,
    pub delimiter: char,
    pub encoding: &'static str,
}

impl Table {
    fn new(delimiter: char, encoding: &'static str) -> Self {
        Self {
            text: String::new(),
            spans: Vec::new(),
            row_starts: vec![0],
            columns: 0,
            delimiter,
            encoding,
        }
    }

    pub fn rows(&self) -> usize {
        self.row_starts.len() - 1
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn cell(&self, row: usize, col: usize) -> &str {
        let first = self.row_starts[row] as usize;
        let len = self.row_starts[row + 1] as usize - first;

        if col >= len {
            return "";
        }

        let [start, end] = self.spans[first + col];
        &self.text[start as usize..end as usize]
    }

    /// Salin nilai ke buffer (dipakai parser ber-kutip yang perlu unescape).
    fn push_cell(&mut self, value: &str) -> Result<(), String> {
        let start = self.text.len();
        self.text.push_str(value);
        self.push_span(start, self.text.len())
    }

    fn push_span(&mut self, start: usize, end: usize) -> Result<(), String> {
        let too_big = || "File terlalu besar (> 4 GB).".to_string();
        let start = u32::try_from(start).map_err(|_| too_big())?;
        let end = u32::try_from(end).map_err(|_| too_big())?;
        self.spans.push([start, end]);
        Ok(())
    }

    fn end_row(&mut self) -> Result<(), String> {
        let count = u32::try_from(self.spans.len()).map_err(|_| "Jumlah sel terlalu banyak.")?;
        let len = (count - self.row_starts.last().copied().unwrap_or(0)) as usize;

        self.columns = self.columns.max(len);
        self.row_starts.push(count);
        Ok(())
    }
}

// ============================================================
// PEMBACAAN FILE
// ============================================================

pub fn read_table(path: &Path) -> Result<Table, String> {
    let bytes = fs::read(path).map_err(|error| format!("Tidak dapat membaca file: {error}"))?;
    parse_owned(bytes)
}

pub fn read_table_with_separator(path: &Path, separator: Separator) -> Result<Table, String> {
    let bytes = fs::read(path).map_err(|error| format!("Tidak dapat membaca file: {error}"))?;
    parse_owned_with_separator(bytes, separator)
}

#[cfg(test)]
pub fn parse_bytes(bytes: &[u8]) -> Result<Table, String> {
    parse_owned(bytes.to_vec())
}

#[cfg(test)]
fn parse_bytes_with_separator(bytes: &[u8], separator: Separator) -> Result<Table, String> {
    parse_owned_with_separator(bytes.to_vec(), separator)
}

pub fn parse_owned(bytes: Vec<u8>) -> Result<Table, String> {
    parse_decoded(bytes, None)
}

fn parse_owned_with_separator(bytes: Vec<u8>, separator: Separator) -> Result<Table, String> {
    parse_decoded(bytes, Some(separator))
}

fn parse_decoded(bytes: Vec<u8>, separator: Option<Separator>) -> Result<Table, String> {
    let (content, encoding) = decode_text(bytes)?;
    let (delimiter, has_terminator) = sniff_delimiter(&content, separator);

    let mut table = Table::new(delimiter, encoding);

    if delimiter == '|' {
        // File berpemisah pipa (DAT) tidak memakai kutip: jalur cepat tanpa
        // alokasi per sel, rentang langsung menunjuk ke isi file.
        let extra = parse_plain(&content, delimiter, has_terminator, &mut table)?;
        table.text = content;
        // Record yang disambung (backslash di akhir baris) disimpan di belakang isi file.
        table.text.push_str(&extra);
    } else {
        table.text.reserve(content.len());
        let expected = expected_delimiters(sample_records(&content, true).into_iter(), delimiter, true);
        parse_content(&content, delimiter, has_terminator, true, expected, &mut table)?;
        table.text.shrink_to_fit();
    }

    table.spans.shrink_to_fit();
    table.row_starts.shrink_to_fit();

    if table.rows() == 0 {
        return Err("File tidak memiliki data.".to_string());
    }

    Ok(table)
}

/// Jumlah delimiter yang paling umum per record (modus); acuan untuk
/// mengenali record yang terpotong.
fn expected_delimiters<'a>(records: impl Iterator<Item = &'a str>, delimiter: char, quotes: bool) -> usize {
    let mut counts: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();

    for record in records {
        if !record.trim().is_empty() {
            *counts.entry(count_outside_quotes(record, delimiter, quotes)).or_default() += 1;
        }
    }

    counts
        .into_iter()
        .max_by_key(|&(delimiters, n)| (n, delimiters))
        .map(|(delimiters, _)| delimiters)
        .unwrap_or(0)
}

/// Baris yang berakhir backslash dan kolomnya belum lengkap: pindah baris
/// sesudahnya adalah bagian data (hasil export yang meng-escape baris baru),
/// bukan awal record baru.
fn continues_record(line: &str, delimiters: usize, expected: usize) -> bool {
    delimiters < expected && line.trim_end().ends_with('\\')
}

/// Parser cepat untuk file tanpa kutip: memecah per baris lalu per delimiter.
/// Mengembalikan teks tambahan untuk record yang disambung dari beberapa baris;
/// rentangnya sudah diberi offset sesudah akhir `content`.
fn parse_plain(content: &str, delimiter: char, has_terminator: bool, table: &mut Table) -> Result<String, String> {
    let base = content.as_ptr() as usize;

    // File dengan akhir baris CR saja (format Mac lama).
    let newline = if !content.contains('\n') && content.contains('\r') { '\r' } else { '\n' };

    // Record diakhiri delimiter (`a|b|`) = format UNLOAD Informix, yang
    // memakai backslash sebagai karakter escape.
    if has_terminator {
        return parse_escaped(content, delimiter, newline, table);
    }

    let split_lines = || content.split(newline).map(|line| line.strip_suffix('\r').unwrap_or(line));

    let expected = expected_delimiters(split_lines(), delimiter, false);

    let estimated_rows = content.len() / 48 + 1;
    table.row_starts.reserve(estimated_rows);

    let mut extra = String::new();
    let mut lines = split_lines().peekable();

    while let Some(line) = lines.next() {
        if line.trim().is_empty() {
            continue;
        }

        let mut delimiters = line.matches(delimiter).count();

        if continues_record(line, delimiters, expected) && lines.peek().is_some() {
            // Sambung baris berikutnya ke record ini; pindah baris jadi spasi.
            let mut joined = line.to_string();
            while continues_record(&joined, delimiters, expected) {
                let Some(next) = lines.next() else { break };
                joined.push(' ');
                joined.push_str(next);
                delimiters += next.matches(delimiter).count();
            }

            let offset = content.len() + extra.len();
            push_fields(table, &joined, offset, delimiter, has_terminator)?;
            extra.push_str(&joined);
        } else {
            push_fields(table, line, line.as_ptr() as usize - base, delimiter, has_terminator)?;
        }
    }

    Ok(extra)
}

/// Parser format UNLOAD Informix: backslash meng-escape karakter berikutnya.
/// `\\` → `\`, `\|` → `|` (bagian data, bukan pemisah), dan `\` + pindah
/// baris → pindah baris di dalam data (disimpan sebagai spasi), bukan record
/// baru. Baris tanpa backslash memakai jalur cepat tanpa salinan.
fn parse_escaped(content: &str, delimiter: char, newline: char, table: &mut Table) -> Result<String, String> {
    let mut extra = String::new();
    let mut fields: Vec<String> = Vec::new();
    let mut pos = 0;

    table.row_starts.reserve(content.len() / 48 + 1);

    while pos < content.len() {
        let end = content[pos..].find(newline).map_or(content.len(), |i| pos + i);
        let raw_line = &content[pos..end];
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);

        if !line.contains('\\') {
            if !line.trim().is_empty() {
                push_fields(table, line, pos, delimiter, true)?;
            }
            pos = end + 1;
            continue;
        }

        // Record dengan escape: baca sampai pindah baris yang tidak di-escape.
        fields.clear();
        let mut field = String::new();
        let mut next_pos = content.len();
        let mut chars = content[pos..].char_indices();

        while let Some((i, c)) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    // Escape pada CRLF: lewati CR dan LF sekaligus.
                    Some((_, '\r')) if newline == '\n' && chars.clone().next().map(|(_, n)| n) == Some('\n') => {
                        chars.next();
                        push_line_break(&mut field);
                    }
                    Some((_, n)) if n == newline => push_line_break(&mut field),
                    Some((_, n)) => field.push(n),
                    None => field.push('\\'),
                }
            } else if c == delimiter {
                fields.push(std::mem::take(&mut field));
            } else if c == newline {
                next_pos = pos + i + c.len_utf8();
                break;
            } else {
                field.push(c);
            }
        }
        fields.push(field);

        if fields.len() > 1 || fields.iter().any(|f| !f.trim().is_empty()) {
            // Buang field kosong sesudah delimiter penutup.
            if fields.len() > 1 && fields.last().is_some_and(|f| f.trim().is_empty()) {
                fields.pop();
            }
            for value in &fields {
                let value = value.trim();
                let start = content.len() + extra.len();
                extra.push_str(value);
                table.push_span(start, start + value.len())?;
            }
            table.end_row()?;
        }

        pos = next_pos;
    }

    Ok(extra)
}

/// Pindah baris di dalam data disimpan sebagai satu spasi; CR yang
/// mendahuluinya (baris baru gaya Windows) ikut dibuang.
fn push_line_break(field: &mut String) {
    if field.ends_with('\r') {
        field.pop();
    }
    field.push(' ');
}

/// Tambahkan satu record; `offset` = posisi awal `line` di teks tabel.
fn push_fields(table: &mut Table, line: &str, offset: usize, delimiter: char, has_terminator: bool) -> Result<(), String> {
    let line_start = line.as_ptr() as usize;
    let row_start = table.spans.len();

    for field in line.split(delimiter) {
        let field = field.trim();
        let start = offset + (field.as_ptr() as usize - line_start);
        table.push_span(start, start + field.len())?;
    }

    // Buang satu field kosong terakhir bila file memakai delimiter penutup.
    let fields = table.spans.len() - row_start;
    if has_terminator && fields > 1 && table.spans.last().is_some_and(|[a, b]| a == b) {
        table.spans.pop();
    }

    table.end_row()
}

/// Parser berbasis aliran karakter: mendukung field ber-kutip ("a|b", "a""b")
/// termasuk baris baru di dalam kutip, CRLF/LF/CR, dan delimiter penutup baris.
fn parse_content(
    content: &str,
    delimiter: char,
    has_terminator: bool,
    quotes: bool,
    expected_delimiters: usize,
    table: &mut Table,
) -> Result<(), String> {
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut in_quotes = false;
    let mut line_has_content = false;

    let mut chars = content.chars().peekable();

    let finish_field = |fields: &mut Vec<String>, field: &mut String, quoted: &mut bool| {
        let value = if *quoted {
            std::mem::take(field)
        } else {
            let trimmed = field.trim().to_string();
            field.clear();
            trimmed
        };
        fields.push(value);
        *quoted = false;
    };

    let finish_row = |fields: &mut Vec<String>,
                      line_has_content: &mut bool,
                      table: &mut Table|
     -> Result<(), String> {
        if *line_has_content {
            // Buang satu field kosong terakhir bila file memakai delimiter penutup.
            if has_terminator
                && fields.len() > 1
                && fields.last().is_some_and(String::is_empty)
            {
                fields.pop();
            }

            for value in fields.iter() {
                table.push_cell(value)?;
            }
            table.end_row()?;
        }

        fields.clear();
        *line_has_content = false;
        Ok(())
    };

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }

        match c {
            '"' if quotes && !quoted && field.trim().is_empty() => {
                field.clear();
                quoted = true;
                in_quotes = true;
                line_has_content = true;
            }
            c if c == delimiter => {
                finish_field(&mut fields, &mut field, &mut quoted);
                line_has_content = true;
            }
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                // Backslash sebelum pindah baris pada record yang belum lengkap:
                // bagian data, bukan record baru.
                if !quoted
                    && fields.len() < expected_delimiters
                    && field.trim_end().ends_with('\\')
                    && chars.peek().is_some()
                {
                    field.push(' ');
                    continue;
                }
                finish_field(&mut fields, &mut field, &mut quoted);
                finish_row(&mut fields, &mut line_has_content, table)?;
            }
            c => {
                // Teks sesudah kutip penutup tetap diterima (toleran).
                if !c.is_whitespace() {
                    line_has_content = true;
                }
                field.push(c);
            }
        }
    }

    finish_field(&mut fields, &mut field, &mut quoted);
    finish_row(&mut fields, &mut line_has_content, table)
}

/// Tentukan delimiter dari sampel baris. Prioritas: `|`, tab, `;`, `,`;
/// kandidat pertama yang muncul di >= 80% record dipilih.
/// Juga mendeteksi apakah setiap baris diakhiri delimiter (`a|b|`).
fn sniff_delimiter(content: &str, separator: Option<Separator>) -> (char, bool) {
    let mut end = content.len().min(256 * 1024);
    while !content.is_char_boundary(end) {
        end -= 1;
    }
    let head = &content[..end];

    let chosen = if let Some(delimiter) = separator.and_then(Separator::as_char) {
        delimiter
    } else {
        let mut chosen = '|';

        for candidate in ['|', '\t', ';', ','] {
            let records = sniff_records(head, candidate != '|');
            let with = records
                .iter()
                .filter(|record| count_outside_quotes(record, candidate, candidate != '|') > 0)
                .count();

            if !records.is_empty() && with * 10 >= records.len() * 8 {
                chosen = candidate;
                break;
            }
        }
        chosen
    };

    let records = sniff_records(head, chosen != '|');
    let terminated = records.iter().filter(|r| r.ends_with(chosen)).count();
    let has_terminator = !records.is_empty() && terminated * 10 >= records.len() * 9;

    (chosen, has_terminator)
}

/// Sampel untuk deteksi delimiter: baris yang berakhir backslash (record
/// terpotong oleh pindah baris di dalam data) tidak diikutkan.
fn sniff_records(text: &str, quotes: bool) -> Vec<&str> {
    let mut records = sample_records(text, quotes);
    let complete = records.iter().filter(|r| !r.ends_with('\\')).count();
    if complete > 0 {
        records.retain(|r| !r.ends_with('\\'));
    }
    records
}

/// Hingga 200 record tidak kosong; dengan `quotes`, baris baru di dalam
/// kutip tidak memutus record.
fn sample_records(text: &str, quotes: bool) -> Vec<&str> {
    let mut records = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    // CR di tengah data bukan akhir baris; CR hanya dipakai bila file tidak punya LF.
    let newline = if !text.contains('\n') && text.contains('\r') { '\r' } else { '\n' };

    for (i, c) in text.char_indices() {
        match c {
            '"' if quotes => in_quotes = !in_quotes,
            c if c == newline && !in_quotes => {
                let record = text[start..i].trim();
                if !record.is_empty() {
                    records.push(record);
                    if records.len() >= 200 {
                        return records;
                    }
                }
                start = i + 1;
            }
            _ => {}
        }
    }

    let record = text[start..].trim();
    if !record.is_empty() && records.len() < 200 {
        records.push(record);
    }
    records
}

fn count_outside_quotes(line: &str, delimiter: char, quotes: bool) -> usize {
    let mut in_quotes = false;
    let mut count = 0;

    for c in line.chars() {
        if c == '"' && quotes {
            in_quotes = !in_quotes;
        } else if c == delimiter && !in_quotes {
            count += 1;
        }
    }

    count
}

// ============================================================
// ENCODING
// ============================================================

fn decode_text(mut bytes: Vec<u8>) -> Result<(String, &'static str), String> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes.drain(..3);
        return String::from_utf8(bytes)
            .map(|text| (text, "UTF-8"))
            .map_err(|error| format!("Encoding UTF-8 tidak valid: {error}"));
    }

    if let Some(content) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(content, u16::from_le_bytes).map(|text| (text, "UTF-16 LE"));
    }

    if let Some(content) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(content, u16::from_be_bytes).map(|text| (text, "UTF-16 BE"));
    }

    // UTF-16 tanpa BOM: banyak byte nol di posisi ganjil/genap.
    if bytes.len() >= 4 {
        let sample = &bytes[..bytes.len().min(4096) & !1];
        let zeros_odd = sample.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        let zeros_even = sample.iter().step_by(2).filter(|&&b| b == 0).count();
        let half = sample.len() / 2;

        if zeros_odd * 10 >= half * 9 {
            return decode_utf16(&bytes, u16::from_le_bytes).map(|text| (text, "UTF-16 LE"));
        }
        if zeros_even * 10 >= half * 9 {
            return decode_utf16(&bytes, u16::from_be_bytes).map(|text| (text, "UTF-16 BE"));
        }
    }

    // UTF-8 divalidasi tanpa menyalin buffer.
    match String::from_utf8(bytes) {
        Ok(text) => Ok((text, "UTF-8")),
        Err(error) => Ok(decode_mixed(&error.into_bytes())),
    }
}

/// File yang hampir seluruhnya UTF-8 tetapi memuat beberapa byte rusak
/// (mis. karakter UTF-8 terpotong oleh lebar kolom CHAR di database):
/// urutan UTF-8 yang valid tetap UTF-8, hanya byte rusak yang dibaca sebagai
/// Windows-1252. File yang memang Windows-1252 dibaca utuh sebagai Windows-1252.
fn decode_mixed(bytes: &[u8]) -> (String, &'static str) {
    let mut utf8_chars = 0usize;
    let mut invalid = 0usize;

    for chunk in bytes.utf8_chunks() {
        utf8_chars += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        invalid += chunk.invalid().len();
    }

    if utf8_chars <= invalid {
        return (bytes.iter().map(|&b| cp1252(b)).collect(), "Windows-1252");
    }

    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().iter().map(|&b| cp1252(b)));
    }
    (text, "UTF-8 (sebagian Windows-1252)")
}

fn decode_utf16(bytes: &[u8], to_unit: fn([u8; 2]) -> u16) -> Result<String, String> {
    if bytes.len() % 2 != 0 {
        return Err("File UTF-16 memiliki panjang byte tidak valid.".into());
    }

    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| to_unit([chunk[0], chunk[1]]))
        .collect();

    String::from_utf16(&units).map_err(|error| format!("Encoding UTF-16 tidak valid: {error}"))
}

fn cp1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];

    match byte {
        0x80..=0x9F => HIGH[(byte - 0x80) as usize],
        _ => byte as char,
    }
}

// ============================================================
// TEST
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(table: &Table) -> Vec<Vec<String>> {
        (0..table.rows())
            .map(|r| {
                (0..table.columns())
                    .map(|c| table.cell(r, c).to_string())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn pipe_with_terminator() {
        let table = parse_bytes(b"05-12-2025|KTP- 3263|24|40300.0||\n05-12-2025|X|1|0.0|5|\n").unwrap();
        assert_eq!(table.delimiter, '|');
        assert_eq!(table.columns(), 5);
        assert_eq!(
            rows(&table),
            vec![
                vec!["05-12-2025", "KTP- 3263", "24", "40300.0", ""],
                vec!["05-12-2025", "X", "1", "0.0", "5"],
            ]
        );
    }

    #[test]
    fn pipe_without_terminator_keeps_trailing_empty() {
        let table = parse_bytes(b"a|b|\r\nc|d|e\r\nf|g|h\r\n").unwrap();
        assert_eq!(table.columns(), 3);
        assert_eq!(table.cell(0, 2), "");
        assert_eq!(table.cell(1, 2), "e");
    }

    #[test]
    fn csv_quotes_and_blank_lines() {
        let table = parse_bytes(b"nama,nilai\n\"Budi, S.E.\",\"1.234,5\"\n\n\"a \"\"b\"\"\nc\",2\n").unwrap();
        assert_eq!(table.delimiter, ',');
        assert_eq!(
            rows(&table),
            vec![
                vec!["nama", "nilai"],
                vec!["Budi, S.E.", "1.234,5"],
                vec!["a \"b\"\nc", "2"],
            ]
        );
    }

    #[test]
    fn backslash_before_newline_continues_record() {
        // Nilai "KTP\" terpotong export menjadi dua baris.
        let table = parse_bytes(
            b"05-12-2025|KTP\\\n 3263|24|40300.0|\n06-12-2025|KTP 1|1|0.0|\n07-12-2025|KTP 2|1|0.0|\n",
        )
        .unwrap();
        assert_eq!(table.rows(), 3);
        assert_eq!(table.columns(), 4);
        // Format Informix: backslash adalah escape, pindah baris jadi spasi.
        assert_eq!(table.cell(0, 1), "KTP  3263");
        assert_eq!(table.cell(0, 2), "24");
        assert_eq!(table.cell(0, 3), "40300.0");
        assert_eq!(table.cell(1, 1), "KTP 1");

        // Backslash diikuti CRLF dan beberapa baris kosong di dalam nilai.
        let table = parse_bytes(b"a\\\r\n\\\r\nb|c|d\r\n1|2|3\r\n4|5|6\r\n").unwrap();
        assert_eq!(table.rows(), 3);
        assert_eq!(table.cell(0, 0), "a\\ \\ b");
        assert_eq!(table.cell(0, 2), "d");
    }

    #[test]
    fn informix_escapes() {
        let table = parse_bytes(
            b"0|R4/X\r\\\n/KUB|q|\n1|A\\\\B|x|\n2|L.02166897.N\\\\||y|\n3|a\\|b|z|\n4|ARIBOWO\r\\\r\n|w|\r\n5|u\\\\\\\\\\\\|v|\n",
        )
        .unwrap();
        assert_eq!(table.rows(), 6);
        assert_eq!(table.columns(), 4);
        // CR + \ + LF di dalam data: satu spasi, tanpa sisa CR/backslash.
        assert_eq!(table.cell(0, 1), "R4/X /KUB");
        assert_eq!(table.cell(0, 2), "q");
        // \\ -> \
        assert_eq!(table.cell(1, 1), "A\\B");
        // \\ lalu delimiter asli: kolom kosong sesudahnya tetap ada.
        assert_eq!(table.cell(2, 1), "L.02166897.N\\");
        assert_eq!(table.cell(2, 2), "");
        assert_eq!(table.cell(2, 3), "y");
        // \| -> | sebagai data, kolom tidak bergeser.
        assert_eq!(table.cell(3, 1), "a|b");
        assert_eq!(table.cell(3, 2), "z");
        // CR lalu \ + CRLF: satu record.
        assert_eq!(table.cell(4, 1), "ARIBOWO");
        assert_eq!(table.cell(4, 2), "w");
        assert_eq!(table.cell(5, 1), "u\\\\\\");
    }

    #[test]
    fn mixed_utf8_with_broken_bytes() {
        // NBSP UTF-8 yang valid + satu byte C2 yatim (karakter terpotong).
        let table = parse_bytes(b"HILUX\xc2\xa0\xc2\xa0|A|\nX \xc2|B|\n").unwrap();
        assert_eq!(table.encoding, "UTF-8 (sebagian Windows-1252)");
        assert_eq!(table.cell(0, 0), "HILUX");
        assert_eq!(table.cell(1, 0), "X \u{c2}");
    }

    #[test]
    fn backslash_kept_when_record_complete() {
        // Kolom terakhir memang berakhir backslash: record sudah lengkap.
        let table = parse_bytes(b"a|b|c\\\n1|2|3\n4|5|6\n").unwrap();
        assert_eq!(table.rows(), 3);
        assert_eq!(table.cell(0, 2), "c\\");
        assert_eq!(table.cell(1, 0), "1");

        // Backslash di tengah nilai tidak berpengaruh.
        let table = parse_bytes(b"A\\B|1\nC|2\n").unwrap();
        assert_eq!(table.cell(0, 0), "A\\B");
        assert_eq!(table.rows(), 2);
    }

    #[test]
    fn backslash_continuation_in_csv() {
        let table = parse_bytes(b"nama;nilai\nJL. A\\\nB;5\nC;6\n").unwrap();
        assert_eq!(table.delimiter, ';');
        assert_eq!(table.rows(), 3);
        assert_eq!(table.cell(1, 0), "JL. A\\ B");
        assert_eq!(table.cell(1, 1), "5");
    }

    #[test]
    fn pipe_ignores_quotes() {
        let table = parse_bytes(b"\"ukuran 5|2\n").unwrap();
        assert_eq!(table.cell(0, 0), "\"ukuran 5");
        assert_eq!(table.cell(0, 1), "2");
    }

    #[test]
    fn semicolon_preferred_over_comma() {
        let table = parse_bytes(b"a;1,5\nb;2,25\n").unwrap();
        assert_eq!(table.delimiter, ';');
        assert_eq!(table.cell(1, 1), "2,25");
    }

    #[test]
    fn selected_separator_overrides_detection() {
        let table = parse_bytes_with_separator(b"a|b,c\n1|2,3\n", Separator::Comma).unwrap();
        assert_eq!(table.delimiter, ',');
        assert_eq!(table.columns(), 2);
        assert_eq!(table.cell(0, 0), "a|b");
        assert_eq!(table.cell(1, 1), "3");
    }

    #[test]
    fn auto_separator_detects_delimiter() {
        let table = parse_bytes_with_separator(b"a,b\n1,2\n", Separator::Auto).unwrap();
        assert_eq!(table.delimiter, ',');
        assert_eq!(Separator::from_char(table.delimiter), Some(Separator::Comma));
        assert_eq!(table.columns(), 2);
        assert_eq!(table.cell(1, 1), "2");
    }

    #[test]
    fn utf16_and_cp1252() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "a|é\n".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let table = parse_bytes(&bytes).unwrap();
        assert_eq!(table.cell(0, 1), "é");

        let table = parse_bytes(&[b'a', b'|', 0xE9, 0x80]).unwrap();
        assert_eq!(table.encoding, "Windows-1252");
        assert_eq!(table.cell(0, 1), "é€");
    }
}
