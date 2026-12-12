//! The text the app shows by itself: the titles and file-type names of the native file dialogs,
//! in the language the page last reported. A port of src/shared/main-text.ts (a test keeps the two
//! the same); a key a language does not have reads in English.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    ExportSave,
    ImportSave,
    ImportGameSave,
    ImportShinyDex,
    FilterPelagixSave,
    FilterShinyDex,
    FilterAllFiles,
}

impl Key {
    pub const ALL: [Key; 7] = [Key::ExportSave, Key::ImportSave, Key::ImportGameSave, Key::ImportShinyDex, Key::FilterPelagixSave, Key::FilterShinyDex, Key::FilterAllFiles];

    /// The key as main-text.ts writes it.
    pub fn name(self) -> &'static str {
        match self {
            Key::ExportSave => "dialog.exportSave",
            Key::ImportSave => "dialog.importSave",
            Key::ImportGameSave => "dialog.importGameSave",
            Key::ImportShinyDex => "dialog.importShinyDex",
            Key::FilterPelagixSave => "filter.pelagixSave",
            Key::FilterShinyDex => "filter.shinyDex",
            Key::FilterAllFiles => "filter.allFiles",
        }
    }
}

/// One row per language, in `Key::ALL` order.
const TABLE: [(&str, [&str; 7]); 10] = [
    ("ja", ["Pelagixのセーブをエクスポート", "Pelagixのセーブをインポート", "ゲームのセーブデータからインポート", "ShinyDexからインポート", "Pelagixのセーブ", "ShinyDexのエクスポートまたは保存したページ", "すべてのファイル"]),
    ("en", ["Export Pelagix save", "Import Pelagix save", "Import from a game save", "Import from ShinyDex", "Pelagix save", "ShinyDex export or saved page", "All files"]),
    ("fr", ["Exporter la sauvegarde Pelagix", "Importer une sauvegarde Pelagix", "Importer depuis une sauvegarde de jeu", "Importer depuis ShinyDex", "Sauvegarde Pelagix", "Export ShinyDex ou page enregistrée", "Tous les fichiers"]),
    ("it", ["Esporta salvataggio di Pelagix", "Importa salvataggio di Pelagix", "Importa da un salvataggio di gioco", "Importa da ShinyDex", "Salvataggio di Pelagix", "Esportazione o pagina salvata di ShinyDex", "Tutti i file"]),
    ("de", ["Pelagix-Speicherstand exportieren", "Pelagix-Speicherstand importieren", "Aus einem Spielstand importieren", "Aus ShinyDex importieren", "Pelagix-Speicherstand", "ShinyDex-Export oder gespeicherte Seite", "Alle Dateien"]),
    ("es", ["Exportar guardado de Pelagix", "Importar guardado de Pelagix", "Importar de una partida guardada", "Importar de ShinyDex", "Guardado de Pelagix", "Exportación o página guardada de ShinyDex", "Todos los archivos"]),
    ("es-419", ["Exportar guardado de Pelagix", "Importar guardado de Pelagix", "Importar de una partida guardada", "Importar de ShinyDex", "Guardado de Pelagix", "Exportación o página guardada de ShinyDex", "Todos los archivos"]),
    ("ko", ["Pelagix 세이브 내보내기", "Pelagix 세이브 가져오기", "게임 세이브에서 가져오기", "ShinyDex에서 가져오기", "Pelagix 세이브", "ShinyDex 내보내기 파일 또는 저장한 페이지", "모든 파일"]),
    ("zh-Hans", ["导出 Pelagix 存档", "导入 Pelagix 存档", "从游戏存档导入", "从 ShinyDex 导入", "Pelagix 存档", "ShinyDex 导出文件或保存的网页", "所有文件"]),
    ("zh-Hant", ["匯出 Pelagix 存檔", "匯入 Pelagix 存檔", "從遊戲存檔匯入", "從 ShinyDex 匯入", "Pelagix 存檔", "ShinyDex 匯出檔或儲存的頁面", "所有檔案"]),
];

pub fn main_text(language: &str, key: Key) -> &'static str {
    let index = Key::ALL.iter().position(|k| *k == key).unwrap_or(0);
    let english = TABLE[1].1[index];
    TABLE.iter().find(|(id, _)| *id == language).map(|(_, row)| row[index]).filter(|text| !text.is_empty()).unwrap_or(english)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn falls_back_to_english() {
        assert_eq!(main_text("de", Key::ExportSave), "Pelagix-Speicherstand exportieren");
        assert_eq!(main_text("xx", Key::FilterAllFiles), "All files");
    }

    /// Every text of src/shared/main-text.ts, key by key, is the one this table gives.
    #[test]
    fn says_what_main_text_ts_says() {
        let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/shared/main-text.ts")).unwrap();
        let block = regex::Regex::new(r"(?s)(?:\n  '?([A-Za-z0-9-]+)'?: \{|const ENGLISH = \{)(.*?)\n {0,2}\}").unwrap();
        let line = regex::Regex::new(r"'([a-zA-Z.]+)': '([^']*)'").unwrap();
        let mut checked = 0;
        for captures in block.captures_iter(&source) {
            let language = captures.get(1).map_or("en", |m| m.as_str());
            for pair in line.captures_iter(&captures[2]) {
                let key = Key::ALL.iter().find(|k| k.name() == &pair[1]).unwrap_or_else(|| panic!("unknown key {}", &pair[1]));
                assert_eq!(main_text(language, *key), &pair[2], "{language} {}", &pair[1]);
                checked += 1;
            }
        }
        // English, and the nine other languages: seven texts each.
        assert_eq!(checked, 70);
    }
}
