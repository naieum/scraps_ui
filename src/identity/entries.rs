use super::*;
use std::fmt::Write;
pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn desktop(s: &str) -> String {
    let mut out = s.replace('\\', "\\\\");
    if out.starts_with(' ') {
        out.replace_range(..1, "\\s");
    }
    if out.ends_with(' ') {
        out.pop();
        out.push_str("\\s");
    }
    out
}
/// Encode a single argument. Only standalone desktop field codes survive.
pub fn exec_argument(s: &str) -> String {
    if matches!(s, "%f" | "%F" | "%u" | "%U" | "%i" | "%c" | "%k") {
        return s.into();
    }
    let mut out = String::new();
    let quoted = s.is_empty()
        || s.chars()
            .any(|c| c.is_whitespace() || "\"'\\><~|&;$*?#()\x60".contains(c));
    if quoted {
        out.push('"');
    }
    for c in s.chars() {
        if c == '%' {
            out.push('%');
        }
        if matches!(c, '"' | '$' | '\\' | '\x60') {
            out.push('\\');
        }
        out.push(c);
    }
    if quoted {
        out.push('"');
    }
    desktop(&out)
}
fn exec_line(binary: &str, args: &[String]) -> String {
    std::iter::once(binary)
        .chain(args.iter().map(String::as_str))
        .map(exec_argument)
        .collect::<Vec<_>>()
        .join(" ")
}
fn rc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\"\"")
}
impl AppManifest {
    pub fn desktop_entry(&self) -> String {
        let mut s = format!(
            "[Desktop Entry]\nType=Application\nVersion=1.0\nName={}\nComment={}\nExec={}\nIcon={}\nStartupWMClass={}\nStartupNotify={}\nTerminal={}\nX-scrapsUI-Managed=true\n",
            desktop(&self.name),
            desktop(&self.comment),
            exec_line(self.exec(), &self.exec_args),
            self.icon_name(),
            self.wm_class(),
            self.startup_notify,
            self.terminal
        );
        if let Some(name) = &self.generic_name {
            let _ = writeln!(s, "GenericName={}", desktop(name));
        }
        for (k, list) in [
            ("Categories", &self.categories),
            ("Keywords", &self.keywords),
            ("MimeType", &self.mime_types),
        ] {
            if !list.is_empty() {
                let _ = writeln!(
                    s,
                    "{k}={};",
                    list.iter()
                        .map(|v| desktop(v))
                        .collect::<Vec<_>>()
                        .join(";")
                );
            }
        }
        if !self.actions.is_empty() {
            let _ = writeln!(
                s,
                "Actions={};",
                self.actions
                    .iter()
                    .map(|v| v.id.as_str())
                    .collect::<Vec<_>>()
                    .join(";")
            );
            for a in &self.actions {
                let _ = writeln!(
                    s,
                    "\n[Desktop Action {}]\nName={}\nExec={}",
                    a.id,
                    desktop(&a.name),
                    exec_line(self.exec(), &a.args)
                );
            }
        }
        s
    }
    pub fn metainfo(&self) -> String {
        let mut s = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<component type=\"desktop-application\">\n  <id>{}</id>\n  <metadata_license>CC0-1.0</metadata_license>\n  <name>{}</name>\n  <summary>{}</summary>\n  <launchable type=\"desktop-id\">{}.desktop</launchable>\n",
            self.id,
            xml_escape(&self.name),
            xml_escape(&self.comment),
            self.id
        );
        if let Some(url) = &self.homepage {
            let _ = writeln!(s, "  <url type=\"homepage\">{}</url>", xml_escape(url));
        }
        if let Some(l) = &self.license {
            let _ = writeln!(s, "  <project_license>{}</project_license>", xml_escape(l));
        }
        if let Some(name) = &self.developer_name {
            let _ = writeln!(s, "  <developer_name>{}</developer_name>", xml_escape(name));
        }
        for (group, key, items) in [
            ("categories", "category", &self.categories),
            ("keywords", "keyword", &self.keywords),
            ("provides", "mediatype", &self.mime_types),
        ] {
            if items.is_empty() {
                continue;
            }
            let _ = writeln!(s, "  <{group}>");
            for v in items {
                let _ = writeln!(s, "    <{key}>{}</{key}>", xml_escape(v));
            }
            let _ = writeln!(s, "  </{group}>");
        }
        let _ = writeln!(
            s,
            "  <releases><release version=\"{}\"/></releases>\n</component>",
            xml_escape(&self.version)
        );
        s
    }
    pub fn binary_name(&self) -> &str {
        Path::new(self.exec())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("app")
    }
    pub fn plist(&self) -> String {
        let mut s = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n",
        );
        for (k, v) in [
            ("CFBundleName", &*self.name),
            ("CFBundleDisplayName", &self.name),
            ("CFBundleIdentifier", &self.id),
            ("CFBundleExecutable", self.binary_name()),
            ("CFBundleIconFile", "icon.icns"),
            ("CFBundleVersion", &self.version),
            ("CFBundleShortVersionString", &self.version),
            ("CFBundlePackageType", "APPL"),
        ] {
            let _ = writeln!(s, "  <key>{k}</key><string>{}</string>", xml_escape(v));
        }
        s.push_str("  <key>NSHighResolutionCapable</key><true/>\n</dict>\n</plist>\n");
        s
    }
    pub fn windows_rc(&self) -> String {
        let mut numbers = [0u16; 4];
        for (dst, src) in numbers.iter_mut().zip(self.version.split('.')) {
            *dst = src.split('-').next().unwrap().parse().unwrap_or(0);
        }
        let [a, b, c, d] = numbers;
        let mut s = format!(
            "#pragma code_page(65001)\n#include <windows.h>\n1 ICON \"icon.ico\"\n1 VERSIONINFO\nFILEVERSION {a},{b},{c},{d}\nPRODUCTVERSION {a},{b},{c},{d}\nFILETYPE VFT_APP\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904B0\"\n    BEGIN\n"
        );
        for (k, v) in [
            ("FileDescription", &*self.comment),
            ("ProductName", &self.name),
            ("CompanyName", self.developer_name.as_deref().unwrap_or("")),
            ("FileVersion", &self.version),
            ("ProductVersion", &self.version),
            ("InternalName", &self.id),
            ("OriginalFilename", self.binary_name()),
        ] {
            let _ = writeln!(s, "      VALUE \"{k}\", \"{}\\0\"", rc(v));
        }
        s.push_str("    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n");
        s
    }
    /// Starter recipes. Pin the SDK, sources and permissions for your app.
    pub fn flatpak(&self) -> String {
        let bin = serde_json::to_string(self.binary_name()).unwrap();
        format!(
            "app-id: {}\nruntime: org.freedesktop.Platform\nruntime-version: '25.08'\nsdk: org.freedesktop.Sdk\ncommand: {bin}\nfinish-args:\n  - --share=ipc\n  - --socket=wayland\n  - --socket=fallback-x11\n  - --device=dri\nmodules:\n  - name: app\n    buildsystem: simple\n    build-commands:\n      - cp -r bin share /app/\n    sources:\n      - type: dir\n        path: ../../\n",
            self.id
        )
    }
    pub fn snapcraft(&self) -> String {
        let name = self.id.to_ascii_lowercase().replace(['.', '_'], "-");
        let quote = |s: &str| serde_json::to_string(s).unwrap();
        format!(
            "name: {name}\nversion: {}\nsummary: {}\ndescription: {}\nbase: core24\nconfinement: strict\ngrade: devel\napps:\n  {name}:\n    command: {}\n    plugs: [desktop, wayland, x11, opengl]\nparts:\n  app:\n    plugin: dump\n    source: ../../\n",
            quote(&self.version),
            quote(&self.name),
            quote(&self.comment),
            quote(&format!("bin/{}", self.binary_name()))
        )
    }
}
