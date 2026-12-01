//! The links in the About panel. The window asks for a link by name; the addresses live here, so the
//! window can never make the app open anything else.

use meetesh_core::{Error, Result};

const REPO: &str = "https://github.com/nareshipme/Meetesh";

fn address(id: &str) -> Option<String> {
    Some(match id {
        "repo" => REPO.to_string(),
        "releases" => format!("{REPO}/releases"),
        "issues" => format!("{REPO}/issues"),
        "license" => format!("{REPO}/blob/main/LICENSE"),
        "privacy" => format!("{REPO}#privacy-and-recording-consent"),
        _ => return None,
    })
}

#[tauri::command]
pub fn open_link(id: String) -> Result<()> {
    let url = address(&id).ok_or_else(|| Error::Other("Unknown link".into()))?;
    crate::os_permissions::open_url(&url).map_err(Error::Other)
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn only_known_links_open_and_all_of_them_point_at_the_project() {
        for id in ["repo", "releases", "issues", "license", "privacy"] {
            assert!(address(id).unwrap().starts_with("https://github.com/nareshipme/Meetesh"), "{id}");
        }
        for bad in ["", "https://evil.example", "file:///etc/passwd", "REPO", "repo "] {
            assert!(address(bad).is_none(), "{bad}");
        }
    }
}
