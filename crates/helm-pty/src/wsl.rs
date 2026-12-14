use crate::error::PtyError;

/// Convert a Windows path into its path as seen from WSL.
///
/// Drive paths such as `C:\\Users\\me` become `/mnt/c/Users/me`.
/// UNC paths rooted at `\\wsl.localhost\\<distro>` (or the legacy
/// `\\wsl$\\<distro>`) become distro-relative Linux paths. Already-Linux
/// absolute paths are returned unchanged.
pub fn win_to_wsl_path(path: &str) -> Result<String, PtyError> {
    if path.starts_with('/') {
        return Ok(path.to_owned());
    }

    let normalized = path.replace('/', "\\");
    let lower = normalized.to_ascii_lowercase();
    for prefix in ["\\\\wsl.localhost\\", "\\\\wsl$\\"] {
        if lower.starts_with(prefix) {
            let rest = &normalized[prefix.len()..];
            let mut components = rest.split('\\').filter(|part| !part.is_empty());
            let distro = components.next().ok_or_else(|| PtyError::InvalidWslPath(path.into()))?;
            if distro == "." || distro == ".." {
                return Err(PtyError::InvalidWslPath(path.into()));
            }
            let suffix = components.collect::<Vec<_>>().join("/");
            return Ok(if suffix.is_empty() { "/".to_owned() } else { format!("/{suffix}") });
        }
    }

    let bytes = normalized.as_bytes();
    if bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\' && bytes[0].is_ascii_alphabetic() {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let remainder = normalized[3..].replace('\\', "/");
        return Ok(if remainder.is_empty() {
            format!("/mnt/{drive}")
        } else {
            format!("/mnt/{drive}/{remainder}")
        });
    }

    Err(PtyError::InvalidWslPath(path.into()))
}

#[cfg(test)]
mod tests {
    use super::win_to_wsl_path;

    #[test]
    fn converts_windows_drive_paths() {
        assert_eq!(win_to_wsl_path(r"C:\Users\Ada\project").unwrap(), "/mnt/c/Users/Ada/project");
        assert_eq!(win_to_wsl_path(r"D:\").unwrap(), "/mnt/d");
        assert_eq!(win_to_wsl_path(r"c:\Temp").unwrap(), "/mnt/c/Temp");
    }

    #[test]
    fn converts_wsl_localhost_unc_paths() {
        assert_eq!(win_to_wsl_path(r"\\wsl.localhost\Ubuntu\home\ada").unwrap(), "/home/ada");
        assert_eq!(win_to_wsl_path(r"\\WSL.LOCALHOST\Ubuntu").unwrap(), "/");
    }

    #[test]
    fn converts_legacy_wsl_unc_paths() {
        assert_eq!(win_to_wsl_path(r"\\wsl$\Debian\var\tmp").unwrap(), "/var/tmp");
    }

    #[test]
    fn keeps_linux_absolute_paths() {
        assert_eq!(win_to_wsl_path("/home/ada/project").unwrap(), "/home/ada/project");
    }

    #[test]
    fn rejects_malformed_paths() {
        assert!(win_to_wsl_path(r"C:relative").is_err());
        assert!(win_to_wsl_path(r"\\wsl.localhost\").is_err());
        assert!(win_to_wsl_path("relative/path").is_err());
    }
}
