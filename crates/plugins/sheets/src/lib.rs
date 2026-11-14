//! Spreadsheet files backed by the IronCalc engine in the browser.
//!
//! `.ssheet` stores an IronCalc workbook byte stream in a versioned Stilla
//! envelope. CSV and XLSX files open directly and can be saved in place;
//! every write uses Stilla's file API, so permissions and version history
//! are applied in the usual way.

use include_dir::{Dir, include_dir};
use stilla_plugin_api::{FileHandler, Manifest, Plugin, Registrar, Template};

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../../web/plugins/sheets/dist");

const NEW_SHEET: &[u8] = b"{\"stilla\":\"ssheet/1\",\"workbook\":null}\n";

pub struct Sheets;

impl Plugin for Sheets {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "sheets",
            name: "Sheets",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        r.file_handler(FileHandler {
            id: "sheets.workbook".into(),
            name: "Spreadsheet".into(),
            mimes: vec![
                "application/vnd.stilla.sheet+json".into(),
                "text/csv".into(),
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
            ],
            extensions: vec!["ssheet".into(), "csv".into(), "xlsx".into()],
            priority: 50,
            edits: true,
            immersive: false,
        })
        .template(Template {
            id: "sheets.workbook".into(),
            label: "Spreadsheet".into(),
            file_name: "Untitled.ssheet".into(),
            content: NEW_SHEET,
        })
        .ui(&UI);
    }
}
