//! Penulisan output CSV.
//!
//! Memakai profil dan tipe kolom yang sama dengan output Excel: tanggal
//! dinormalkan, angka ditulis tanpa pemisah ribuan, teks (termasuk kode
//! berawalan nol) ditulis apa adanya.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use chrono::Timelike;

use crate::excel::{ColumnType, ConvertStats, Resolved, Stage, has_header, resolve};
use crate::table::Table;
use crate::value::{ColumnProfile, DateValue, parse_date, parse_number, parse_percentage};

/// Gaya CSV yang dihasilkan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsvStyle {
    /// Pemisah koma, desimal titik, tanggal ISO (yyyy-mm-dd). Untuk diimpor
    /// ke database, aplikasi, atau skrip.
    Standard,
    /// Pemisah titik koma, desimal koma, tanggal dd/mm/yyyy, dengan BOM UTF-8.
    /// Untuk dibuka langsung di Excel berpengaturan Indonesia.
    ExcelIndonesia,
}

impl CsvStyle {
    fn separator(self) -> char {
        match self {
            CsvStyle::Standard => ',',
            CsvStyle::ExcelIndonesia => ';',
        }
    }

    fn decimal(self) -> char {
        match self {
            CsvStyle::Standard => '.',
            CsvStyle::ExcelIndonesia => ',',
        }
    }
}

pub fn convert(
    table: &Table,
    profiles: &[ColumnProfile],
    column_types: &[ColumnType],
    style: CsvStyle,
    output_path: &Path,
    progress: &mut dyn FnMut(Stage),
) -> Result<ConvertStats, String> {
    let io = |e: std::io::Error| format!("Gagal menulis CSV: {e}");
    let file = File::create(output_path).map_err(io)?;
    let mut out = BufWriter::with_capacity(1 << 20, file);

    if style == CsvStyle::ExcelIndonesia {
        out.write_all(b"\xEF\xBB\xBF").map_err(io)?;
    }

    let header = has_header(profiles);
    let data_start = usize::from(header);
    let columns = table.columns();
    let separator = style.separator();
    let resolved: Vec<Resolved> = (0..columns)
        .map(|col| resolve(column_types.get(col).copied().unwrap_or_default(), &profiles[col]))
        .collect();

    let mut stats = ConvertStats {
        rows: table.rows() - data_start,
        sheets: 1,
        text_fallbacks: 0,
        fallback_examples: Vec::new(),
    };

    let mut line = String::with_capacity(1024);

    for row in 0..table.rows() {
        line.clear();

        for col in 0..columns {
            if col > 0 {
                line.push(separator);
            }

            let raw = table.cell(row, col);
            let kind = if row < data_start { Resolved::Text } else { resolved[col] };
            let value = match format_cell(raw, kind, &profiles[col], style) {
                Some(value) => value,
                None => {
                    stats.text_fallbacks += 1;
                    if stats.fallback_examples.len() < 5 {
                        stats
                            .fallback_examples
                            .push(format!("baris {}, kolom {}: \"{raw}\"", row + 1, col + 1));
                    }
                    raw.to_string()
                }
            };

            push_field(&mut line, &value, separator);
        }

        line.push_str("\r\n");
        out.write_all(line.as_bytes()).map_err(io)?;

        if (row + 1) % 5_000 == 0 {
            progress(Stage::Writing {
                rows: row + 1,
                total: table.rows(),
            });
        }
    }

    progress(Stage::Writing {
        rows: table.rows(),
        total: table.rows(),
    });
    progress(Stage::Saving);

    out.flush().map_err(io)?;
    Ok(stats)
}

/// Nilai sel sebagai teks CSV. `None` bila nilai tidak cocok dengan tipe
/// kolomnya (pemanggil menulis teks aslinya dan mencatatnya).
fn format_cell(raw: &str, resolved: Resolved, profile: &ColumnProfile, style: CsvStyle) -> Option<String> {
    if raw.trim().is_empty() {
        return Some(String::new());
    }

    let sep = profile.decimal_sep;

    match resolved {
        Resolved::Text => Some(raw.to_string()),
        Resolved::Integer | Resolved::Decimal(_) | Resolved::Currency(_) => {
            if let Some(number) = parse_number(raw, sep) {
                let decimals = match resolved {
                    // Bilangan bulat tetap bulat kecuali sumbernya memang berpecahan.
                    Resolved::Integer => number.decimals,
                    Resolved::Decimal(d) | Resolved::Currency(d) => d.max(number.decimals),
                    _ => unreachable!(),
                };
                Some(format_number(number.value, decimals, style))
            } else {
                parse_date(raw, profile.date_order, true).map(|date| format_date(&date, None, style))
            }
        }
        Resolved::Percentage(d) => parse_percentage(raw, sep, false).map(|number| match style {
            // Pecahan (0.125) agar mudah diolah program.
            CsvStyle::Standard => format_number(number.value, (d.max(number.decimals)).saturating_add(2), style),
            // Angka persen dengan tanda %, dikenali Excel sebagai persentase.
            CsvStyle::ExcelIndonesia => {
                format!("{}%", format_number(number.value * 100.0, d.max(number.decimals), style))
            }
        }),
        Resolved::Date => parse_date(raw, profile.date_order, true).map(|date| format_date(&date, None, style)),
        Resolved::DateTime { millis, .. } => {
            parse_date(raw, profile.date_order, true).map(|date| format_date(&date, Some(millis), style))
        }
    }
}

fn format_number(value: f64, decimals: u8, style: CsvStyle) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    let text = format!("{:.*}", decimals as usize, value);
    // "-0.00" setelah pembulatan → "0.00".
    let text = if text.starts_with('-') && text[1..].bytes().all(|b| b == b'0' || b == b'.') {
        text[1..].to_string()
    } else {
        text
    };

    match style.decimal() {
        '.' => text,
        c => text.replace('.', &c.to_string()),
    }
}

/// `millis`: `None` = hanya tanggal (jam ditambahkan bila sumbernya punya jam),
/// `Some(_)` = kolom tanggal & waktu.
fn format_date(value: &DateValue, millis: Option<bool>, style: CsvStyle) -> String {
    let date = match style {
        CsvStyle::Standard => value.date.format("%Y-%m-%d").to_string(),
        CsvStyle::ExcelIndonesia => value.date.format("%d/%m/%Y").to_string(),
    };

    let time = match (millis, value.time) {
        (None, None) => return date,
        (_, time) => time.unwrap_or_default(),
    };

    let mut text = format!("{date} {:02}:{:02}:{:02}", time.hour(), time.minute(), time.second());
    if millis == Some(true) {
        text.push_str(&format!(".{:03}", time.nanosecond() / 1_000_000));
    }
    text
}

/// Tambahkan field dengan kutip RFC 4180 bila perlu.
fn push_field(line: &mut String, value: &str, separator: char) {
    let needs_quotes = value.contains(separator)
        || value.contains(['"', '\r', '\n'])
        || value.starts_with(char::is_whitespace)
        || value.ends_with(char::is_whitespace);

    if needs_quotes {
        line.push('"');
        for c in value.chars() {
            if c == '"' {
                line.push('"');
            }
            line.push(c);
        }
        line.push('"');
    } else {
        line.push_str(value);
    }
}

// ============================================================
// TEST
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::parse_bytes;
    use crate::value::profile_table;

    fn run(data: &[u8], style: CsvStyle) -> (String, ConvertStats) {
        let table = parse_bytes(data).unwrap();
        let profiles = profile_table(&table);

        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("dat-to-excel-csv-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.csv");
        let stats = convert(&table, &profiles, &[], style, &path, &mut |_| {}).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        (text, stats)
    }

    const SAMPLE: &[u8] = b"05-12-2025|KTP- 3263|24|40300.0|007|12.5%|05-12-2025 13:45:07|\n\
                            06-12-2025|A;B, \"C\"|1|0.5|010|7%|06-12-2025 08:30:00|\n";

    #[test]
    fn standard_csv() {
        let (text, stats) = run(SAMPLE, CsvStyle::Standard);
        assert_eq!(stats.rows, 2);
        assert_eq!(stats.text_fallbacks, 0);
        assert_eq!(
            text,
            "2025-12-05,KTP- 3263,24,40300.00,007,0.125,2025-12-05 13:45:07\r\n\
             2025-12-06,\"A;B, \"\"C\"\"\",1,0.50,010,0.070,2025-12-06 08:30:00\r\n"
        );
    }

    #[test]
    fn excel_indonesia_csv() {
        let (text, _) = run(SAMPLE, CsvStyle::ExcelIndonesia);
        assert!(text.starts_with('\u{feff}'));
        assert_eq!(
            &text['\u{feff}'.len_utf8()..],
            "05/12/2025;KTP- 3263;24;40300,00;007;12,5%;05/12/2025 13:45:07\r\n\
             06/12/2025;\"A;B, \"\"C\"\"\";1;0,50;010;7,0%;06/12/2025 08:30:00\r\n"
        );
    }

    #[test]
    fn header_and_fallback() {
        let (text, stats) = run(b"tanggal;jumlah\n05-12-2025;1.500,25\n06-12-2025;-200\n", CsvStyle::Standard);
        assert_eq!(text, "tanggal,jumlah\r\n2025-12-05,1500.25\r\n2025-12-06,-200.00\r\n");
        assert_eq!(stats.rows, 2);

        let p = &profile_table(&parse_bytes(b"1\n2\n").unwrap())[0];
        assert_eq!(format_cell("x", Resolved::Integer, p, CsvStyle::Standard), None);
        assert_eq!(format_cell("-0.001", Resolved::Decimal(2), p, CsvStyle::Standard).unwrap(), "-0.001");
        assert_eq!(format_number(-0.001, 2, CsvStyle::Standard), "0.00");
    }
}
