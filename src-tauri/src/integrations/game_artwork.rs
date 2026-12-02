use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};

const MAX_LOCAL_IMAGE: u64 = 2 * 1024 * 1024;
const MAX_EPIC_RESPONSE: usize = 6 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum GameCover {
    Image { url: String },
    Epic { title: String, namespace: String },
}

pub(super) fn steam_cover(app_id: &str, roots: &[PathBuf]) -> (Option<PathBuf>, Option<GameCover>) {
    if app_id.is_empty() || !app_id.bytes().all(|c| c.is_ascii_digit()) {
        return (None, None);
    }

    let local = roots.iter().find_map(|root| {
        let cache = root.join("appcache").join("librarycache");
        let game_cache = cache.join(app_id);
        let mut folders = vec![game_cache.clone()];
        if let Ok(entries) = fs::read_dir(&game_cache) {
            folders.extend(
                entries
                    .flatten()
                    .filter(|item| item.path().is_dir())
                    .map(|item| item.path()),
            );
        }
        [
            "library_600x900.jpg",
            "library_600x900.png",
            "library_capsule.jpg",
            "library_capsule.png",
        ]
        .into_iter()
        .find_map(|file| {
            folders
                .iter()
                .map(|folder| folder.join(file))
                .chain(std::iter::once(cache.join(format!("{app_id}_{file}"))))
                .find(|path| path.is_file())
        })
    });

    let remote = GameCover::Image {
        url: format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"),
    };
    (local, Some(remote))
}

pub(super) fn package_image(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative = Path::new(relative);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let path = root.join(relative).canonicalize().ok()?;
    (path.starts_with(root) && path.is_file()).then_some(path)
}

pub(super) fn local_image(path: &Path) -> Option<GameCover> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_LOCAL_IMAGE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_LOCAL_IMAGE {
        return None;
    }
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else {
        return None;
    };
    Some(GameCover::Image {
        url: format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
    })
}

pub(super) fn epic_image_url(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    match url.host_str()? {
        "cdn2.unrealengine.com"
        | "cdn1.epicgames.com"
        | "cdn.epicgames.com"
        | "static-assets-prod.epicgames.com" => Some(url.to_string()),
        _ => None,
    }
}

fn epic_slug(title: &str) -> String {
    title
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn epic_product_cover(product: &Value, namespace: &str) -> Option<String> {
    if product.get("namespace")?.as_str()? != namespace {
        return None;
    }
    let hero = product
        .get("pages")?
        .as_array()?
        .iter()
        .find(|page| page.get("type").and_then(Value::as_str) == Some("productHome"))?
        .pointer("/data/hero")?;
    ["portraitBackgroundImageUrl", "backgroundImageUrl"]
        .into_iter()
        .find_map(|field| {
            hero.get(field)
                .and_then(Value::as_str)
                .and_then(epic_image_url)
        })
}

#[tauri::command]
pub async fn epic_game_cover(title: String, namespace: String) -> Option<String> {
    if title.is_empty() || title.len() > 256 || namespace.is_empty() || namespace.len() > 96 {
        return None;
    }

    let slug = epic_slug(&title);
    if slug.is_empty() {
        return None;
    }
    let shortened = [
        "-enhanced",
        "-standard-edition",
        "-deluxe-edition",
        "-ultimate-edition",
    ]
    .into_iter()
    .find_map(|suffix| slug.strip_suffix(suffix));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    for candidate in std::iter::once(slug.as_str()).chain(shortened) {
        let url = format!(
            "https://store-content.ak.epicgames.com/api/en-US/content/products/{candidate}"
        );
        let Ok(response) = client.get(url).send().await else {
            break;
        };
        let Ok(mut response) = response.error_for_status() else {
            continue;
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > MAX_EPIC_RESPONSE {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        if let Ok(product) = serde_json::from_slice::<Value>(&bytes) {
            if let Some(art) = epic_product_cover(&product, &namespace) {
                return Some(art);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epic_covers_require_matching_products_and_trusted_hosts() {
        let mut product = serde_json::json!({
            "namespace": "example",
            "pages": [{"type": "productHome", "data": {"hero": {
                "portraitBackgroundImageUrl": "https://example.com/other.jpg",
                "backgroundImageUrl": "https://cdn2.unrealengine.com/example-wide.jpg"
            }}}]
        });
        assert_eq!(epic_product_cover(&product, "other"), None);
        assert_eq!(
            epic_product_cover(&product, "example").as_deref(),
            Some("https://cdn2.unrealengine.com/example-wide.jpg")
        );
        product["pages"][0]["data"]["hero"]["portraitBackgroundImageUrl"] =
            "https://cdn2.unrealengine.com/example-portrait.jpg".into();
        assert_eq!(
            epic_product_cover(&product, "example").as_deref(),
            Some("https://cdn2.unrealengine.com/example-portrait.jpg")
        );
    }

    #[test]
    fn steam_prefers_local_portrait_and_rejects_invalid_ids() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("appcache/librarycache/42/hash");
        fs::create_dir_all(&cache).unwrap();
        let cover_path = cache.join("library_capsule.jpg");
        fs::write(&cover_path, b"\xff\xd8\xff").unwrap();
        let (local, _) = steam_cover("42", &[dir.path().to_owned()]);
        assert_eq!(local.as_deref(), Some(cover_path.as_path()));
        assert!(local_image(local.as_deref().unwrap()).is_some());
        assert!(steam_cover("../42", &[]).1.is_none());
    }
}
