# DatToExcel

**A lightweight desktop application for converting pipe-delimited `.dat` files into Excel `.xlsx` workbooks.**

DatToExcel is a native desktop application built with Rust that helps users convert structured text data into Excel spreadsheets without manually importing and formatting data.

It provides a graphical interface for selecting source files, previewing data, configuring column data types, and exporting the results to Excel.


<img width="1312" height="924" alt="image" src="https://github.com/user-attachments/assets/4e50772a-a614-4913-a199-7800830aadbe" />


## Features

- **DAT to Excel conversion** — Convert pipe-delimited `.dat` files into `.xlsx` workbooks.
- **Native desktop GUI** — Simple graphical interface powered by egui.
- **Data preview** — Preview sample records before converting a file.
- **Flexible column handling** — Work with different column structures without requiring a fixed configuration file.
- **Column data type selection** — Configure how individual columns are interpreted during conversion.
- **Automatic data parsing** — Parse supported numeric, date, boolean, percentage, and other data types according to the selected conversion settings.
- **Native Excel values** — Export supported numbers and dates as actual Excel cell values rather than plain text.
- **Localized decimal formatting** — Support decimal values displayed using a comma separator where appropriate.
- **Efficient XLSX generation** — Use Rust and `rust_xlsxwriter` for workbook generation.
- **Cross-platform development** — Build from source on supported platforms where the required Rust dependencies are available.
- **Lightweight implementation** — Designed as a standalone desktop utility without requiring a web server.

## Use Cases

DatToExcel is useful when you need to:

- Convert legacy `.dat` exports into Excel spreadsheets.
- Analyze pipe-delimited data using Microsoft Excel or LibreOffice Calc.
- Preserve numeric values as numbers for calculations and reporting.
- Import datasets containing dates, amounts, percentages, and other structured values.
- Preview and configure data before generating the final workbook.

## Example

### Input file

A DAT file using `|` as the field separator:

```text
ID|NAME|AMOUNT|DATE
1|Product A|1500.75|2025-12-31
2|Product B|2750.50|2026-01-15
3|Product C|3200.00|2026-02-28
```

### Output

The generated Excel workbook contains the corresponding columns and records.

| ID | NAME | AMOUNT | DATE |
|---:|---|---:|---|
| 1 | Product A | 1500.75 | 2025-12-31 |
| 2 | Product B | 2750.50 | 2026-01-15 |
| 3 | Product C | 3200.00 | 2026-02-28 |

*This example illustrates the expected conversion workflow. Actual column types and date interpretation depend on the conversion settings and input data.*

## Requirements

To build DatToExcel from source, install:

- [Rust](https://www.rust-lang.org/tools/install) with Cargo.
- A supported operating system and the development dependencies required by the GUI libraries.
- Git, if you want to clone the repository.

The application uses the following main dependencies:

| Dependency | Purpose |
|---|---|
| `eframe` | Desktop application framework and egui integration |
| `rust_xlsxwriter` | Excel `.xlsx` file generation |
| `rfd` | Native file dialogs |
| `chrono` | Date and time handling |

## Installation

### Option 1: Build from source

Clone the repository:

```bash
git clone https://github.com/walidsj/DatToExcel.git
cd DatToExcel
```

Build and run the application:

```bash
cargo run
```

### Option 2: Build an optimized release

Create an optimized executable for your current target platform:

```bash
cargo build --release
```

The generated executable will be located in the `target/release/` directory.

On Windows, the executable will normally be:

```text
target/release/dat-to-excel.exe
```

On macOS or Linux, the executable will normally be:

```text
target/release/dat-to-excel
```

The exact output and additional packaging requirements depend on the target operating system.

## Usage

1. Launch DatToExcel.
2. Select the source `.dat` file using the file picker.
3. Review the data preview to verify that the columns and records are interpreted correctly.
4. Configure the data type for each column as needed.
5. Check date, numeric, decimal, and other conversion settings.
6. Choose the output location and filename.
7. Start the conversion.
8. Open the resulting `.xlsx` file in Microsoft Excel or another compatible spreadsheet application.

**Tip:** Always verify the preview and selected data types before converting files containing dates, identifiers, leading zeros, or financial amounts.

## Building for Windows from macOS

You can use macOS as your development environment and build a Windows version using a Windows-targeting toolchain.

For example, a Windows GNU x64 build can be attempted with:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

A compatible Windows GNU linker and supporting toolchain are also required. Cross-compiling GUI applications may require additional platform-specific dependencies.

For a reproducible Windows build, a Windows runner in GitHub Actions is another option.

## Project Structure

```text
DatToExcel/
├── .cargo/
├── src/
├── Cargo.toml
├── Cargo.lock
├── .gitignore
└── README.md
```

- `src/` — Application source code.
- `.cargo/` — Cargo-specific configuration.
- `Cargo.toml` — Package metadata and dependencies.
- `Cargo.lock` — Locked dependency versions for reproducible builds.
- `.gitignore` — Files and directories excluded from Git tracking.

## Technology Stack

- **Language:** Rust
- **GUI:** egui / eframe
- **Excel generation:** rust_xlsxwriter
- **Date handling:** chrono
- **File dialogs:** rfd
- **Build system:** Cargo

## Limitations

- Conversion results depend on the structure and quality of the input file.
- Incorrectly selected data types can affect how values are interpreted.
- Date formats and decimal conventions should be verified using the preview.
- Excel has its own limitations on numeric precision and worksheet size.
- Cross-platform builds may require platform-specific toolchains and libraries.

## Contributing

Contributions, bug reports, and suggestions are welcome.

To contribute:

1. Fork this repository.
2. Create a feature branch.
3. Implement and test your changes.
4. Submit a pull request describing the changes.

For bugs or feature requests, please open an issue:

[GitHub Issues](https://github.com/walidsj/DatToExcel/issues)

## License

Please refer to the repository's license information before redistributing or using this project in other applications. If no license has been added yet, a license should be selected and included in the repository.

## Author

**walidsj**

GitHub: [@walidsj](https://github.com/walidsj)

---

*Copyright © 2026 PDE Bapenda*
