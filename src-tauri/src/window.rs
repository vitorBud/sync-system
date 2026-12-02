#[tauri::command]
pub fn resize_panel(
    window: tauri::WebviewWindow,
    expanded: bool,
    width: Option<f64>,
    height: Option<f64>,
) -> Result<(), String> {
    let width = if expanded {
        width.unwrap_or(860.0)
    } else {
        384.0
    };
    let height = if expanded {
        height.unwrap_or(620.0)
    } else {
        80.0
    };
    if !width.is_finite() || !(360.0..=1400.0).contains(&width) {
        return Err("Largura de janela inválida".into());
    }
    if !height.is_finite() || !(80.0..=1600.0).contains(&height) {
        return Err("Altura de janela inválida".into());
    }
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|e| e.to_string())
}
