use std::io;
use std::path::{Path, PathBuf};

use evdev::{AttributeSetRef, Device, KeyCode};

/// 修复输入设备权限的方法：写入日志与排障文档，保持一致。
pub const INPUT_GROUP_HINT: &str = "请把当前用户加入 input 组并重新登录：\n  \
     sudo usermod -aG input \"$USER\"\n  \
     sudo udevadm control --reload-rules && sudo udevadm trigger";

/// 打开事件设备失败时，只有"权限不足"需要提示；设备拔出、被占用等属于瞬时情况。
pub fn is_permission_denied(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::PermissionDenied
}

/// 扫描输入设备目录（如 /dev/input），返回因权限不足而无法打开的 event* 设备路径。
///
/// evdev::enumerate 会静默跳过打不开的设备，因此"没找到键盘"与"没权限读键盘"
/// 在其结果里无法区分；这里单独扫一遍，供启动自检给出准确的提示。
pub fn permission_denied_devices(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut denied: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("event"))
        })
        .filter(|p| {
            Device::open(p)
                .err()
                .is_some_and(|e| is_permission_denied(&e))
        })
        .collect();
    denied.sort();
    denied
}

/// 键盘能力判定：必须具备字母、空格与回车，排除电源键、纯媒体键等设备。
pub fn is_keyboard(keys: &AttributeSetRef<KeyCode>) -> bool {
    keys.contains(KeyCode::KEY_A)
        && keys.contains(KeyCode::KEY_Z)
        && keys.contains(KeyCode::KEY_SPACE)
        && keys.contains(KeyCode::KEY_ENTER)
}

/// include 为空表示全部；exclude 优先于 include；不区分大小写，子串匹配。
pub fn matches_filters(name: &str, include: &[String], exclude: &[String]) -> bool {
    let n = name.to_ascii_lowercase();
    if exclude.iter().any(|p| n.contains(&p.to_ascii_lowercase())) {
        return false;
    }
    include.is_empty() || include.iter().any(|p| n.contains(&p.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{AttributeSet, KeyCode};

    fn keyboard_keys() -> AttributeSet<KeyCode> {
        let mut s = AttributeSet::new();
        for k in [
            KeyCode::KEY_A,
            KeyCode::KEY_Z,
            KeyCode::KEY_SPACE,
            KeyCode::KEY_ENTER,
        ] {
            s.insert(k);
        }
        s
    }

    #[test]
    fn real_keyboard_is_detected() {
        assert!(is_keyboard(&keyboard_keys()));
    }

    #[test]
    fn power_button_is_not_keyboard() {
        let mut s = AttributeSet::new();
        s.insert(KeyCode::KEY_POWER);
        assert!(!is_keyboard(&s));
    }

    #[test]
    fn partial_keys_not_keyboard() {
        let mut s = AttributeSet::new();
        s.insert(KeyCode::KEY_A);
        s.insert(KeyCode::KEY_Z);
        assert!(!is_keyboard(&s));
    }

    #[test]
    fn only_permission_errors_are_reported() {
        assert!(is_permission_denied(&io::Error::new(
            io::ErrorKind::PermissionDenied,
            "os error 13"
        )));
        assert!(!is_permission_denied(&io::Error::new(
            io::ErrorKind::NotFound,
            "device gone"
        )));
    }

    #[test]
    fn missing_directory_means_no_denied_devices() {
        assert!(permission_denied_devices(Path::new("/nonexistent/macctrl-test")).is_empty());
    }

    #[test]
    fn regular_files_are_not_reported_as_denied() {
        // 普通文件打不开的原因不是权限：不应被误报为"权限不足的键盘"。
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("event0"), b"").unwrap();
        assert!(permission_denied_devices(dir.path()).is_empty());
    }

    #[test]
    fn filters_are_case_insensitive_substrings() {
        let inc = vec!["Magic Keyboard".to_string()];
        let exc = vec!["trackpad".to_string()];
        assert!(matches_filters("Apple Magic Keyboard", &inc, &exc));
        assert!(!matches_filters("Apple Magic Trackpad", &inc, &exc));
        assert!(!matches_filters("Dell Keyboard", &inc, &exc));
        assert!(matches_filters("Anything", &[], &[]));
    }

    #[test]
    fn exclude_wins_over_include() {
        let inc = vec!["keyboard".to_string()];
        let exc = vec!["virtual".to_string()];
        assert!(!matches_filters("virtual keyboard", &inc, &exc));
    }
}
