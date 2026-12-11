//! The Microsoft Store package's manifest (`packaging/windows/msix/AppxManifest.xml.in`): the
//! Partner Center identity, the app entry, the capabilities, the logos, and the AppData folders
//! kept out of MSIX file virtualization, which must be the ones `paths.rs` resolves on Windows so
//! the Store app and the plugins share one library.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use kabl_ui::library::paths::{config_dir_in, log_dir_in, user_dir_in, Os};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/windows/msix");

#[derive(Debug, Default)]
struct El {
    name: String,
    attrs: HashMap<String, String>,
    text: String,
    children: Vec<El>,
}

impl El {
    fn from_start(e: &BytesStart) -> El {
        El {
            name: String::from_utf8(e.name().as_ref().to_vec()).unwrap(),
            // The manifest uses no entities, so raw values are the values.
            attrs: e
                .attributes()
                .map(|a| {
                    let a = a.unwrap();
                    let key = String::from_utf8(a.key.as_ref().to_vec()).unwrap();
                    (key, String::from_utf8(a.value.to_vec()).unwrap())
                })
                .collect(),
            ..El::default()
        }
    }

    /// Every element at `path` (qualified names, below this one).
    fn all<'a>(&'a self, path: &[&str]) -> Vec<&'a El> {
        match path {
            [] => vec![self],
            [first, rest @ ..] => self
                .children
                .iter()
                .filter(|c| c.name == *first)
                .flat_map(|c| c.all(rest))
                .collect(),
        }
    }

    /// The one element at `path`.
    fn one(&self, path: &[&str]) -> &El {
        let found = self.all(path);
        assert_eq!(
            found.len(),
            1,
            "expected one {path:?}, found {}",
            found.len()
        );
        found[0]
    }

    fn attr(&self, key: &str) -> &str {
        self.attrs
            .get(key)
            .unwrap_or_else(|| panic!("{} has no {key}", self.name))
    }
}

fn template() -> String {
    std::fs::read_to_string(Path::new(DIR).join("AppxManifest.xml.in")).unwrap()
}

/// The root `Package` element.
fn package() -> El {
    let text = template();
    let mut reader = Reader::from_str(&text);
    reader.config_mut().trim_text(true);
    let mut stack = vec![El::default()];
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) => stack.push(El::from_start(&e)),
            Event::Empty(e) => stack.last_mut().unwrap().children.push(El::from_start(&e)),
            Event::End(_) => {
                let done = stack.pop().unwrap();
                stack.last_mut().unwrap().children.push(done);
            }
            Event::Text(t) => stack.last_mut().unwrap().text += &t.decode().unwrap(),
            Event::GeneralRef(r) => panic!("entity in the manifest: {r:?}"),
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(stack.len(), 1, "unclosed elements");
    let mut root = stack.pop().unwrap();
    assert_eq!(root.children.len(), 1);
    let package = root.children.pop().unwrap();
    assert_eq!(package.name, "Package");
    package
}

#[test]
fn namespaces_are_the_documented_ones() {
    let p = package();
    let prefixes = [
        ("uap", "http://schemas.microsoft.com/appx/manifest/uap/windows10"),
        (
            "rescap",
            "http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities",
        ),
        (
            "desktop6",
            "http://schemas.microsoft.com/appx/manifest/desktop/windows10/6",
        ),
        (
            "virtualization",
            "http://schemas.microsoft.com/appx/manifest/virtualization/windows10",
        ),
    ];
    for (prefix, uri) in prefixes {
        assert_eq!(p.attr(&format!("xmlns:{prefix}")), uri, "xmlns:{prefix}");
    }
    let ignorable: BTreeSet<&str> = p.attr("IgnorableNamespaces").split_whitespace().collect();
    assert_eq!(ignorable, prefixes.iter().map(|(p, _)| *p).collect());
    assert_eq!(
        p.attr("IgnorableNamespaces").split_whitespace().count(),
        prefixes.len(),
        "IgnorableNamespaces lists a prefix twice"
    );
}

#[test]
fn identity_is_the_partner_center_reservation() {
    let p = package();
    let id = p.one(&["Identity"]);
    assert_eq!(id.attr("Name"), "stcksmsh.Kabl");
    assert_eq!(
        id.attr("Publisher"),
        "CN=055D339A-E7FC-4D9E-A433-6DE91082B0F0"
    );
    assert_eq!(id.attr("ProcessorArchitecture"), "x64");
    assert_eq!(p.one(&["Properties", "DisplayName"]).text, "Kabl");
    assert_eq!(
        p.one(&["Properties", "PublisherDisplayName"]).text,
        "stcksmsh"
    );
    let family = p.one(&["Dependencies", "TargetDeviceFamily"]);
    assert_eq!(family.attr("Name"), "Windows.Desktop");
    // 1903: the first release with desktop6:FileSystemWriteVirtualization.
    assert_eq!(family.attr("MinVersion"), "10.0.18362.0");
    assert_eq!(p.one(&["Resources", "Resource"]).attr("Language"), "en-us");
}

#[test]
fn version_is_the_only_placeholder() {
    let text = template();
    assert_eq!(text.matches("@VERSION@").count(), 1);
    assert_eq!(text.matches('@').count(), 2);
    assert_eq!(package().one(&["Identity"]).attr("Version"), "@VERSION@");
}

#[test]
fn the_app_is_kabl_ui_with_full_trust_and_the_microphone() {
    let p = package();
    let app = p.one(&["Applications", "Application"]);
    assert_eq!(app.attr("Id"), "kabl");
    assert_eq!(app.attr("Executable"), "kabl-ui.exe");
    assert_eq!(app.attr("EntryPoint"), "Windows.FullTrustApplication");
    assert_eq!(app.one(&["uap:VisualElements"]).attr("DisplayName"), "Kabl");
    let rescap: BTreeSet<&str> = p
        .all(&["Capabilities", "rescap:Capability"])
        .iter()
        .map(|c| c.attr("Name"))
        .collect();
    assert_eq!(
        rescap,
        BTreeSet::from(["runFullTrust", "unvirtualizedResources"])
    );
    // kabl-ui records audio input (crates/standalone/src/input.rs).
    assert_eq!(
        p.one(&["Capabilities", "DeviceCapability"]).attr("Name"),
        "microphone"
    );
}

/// The fake Windows environment and what each known folder stands for in it.
const ROAMING: &str = r"C:\Users\u\AppData\Roaming";
const LOCAL: &str = r"C:\Users\u\AppData\Local";

fn windows_env(key: &str) -> Option<OsString> {
    match key {
        "APPDATA" => Some(ROAMING.into()),
        "LOCALAPPDATA" => Some(LOCAL.into()),
        _ => None,
    }
}

/// `$(KnownFolder:X)\a\b` in the fake environment.
fn resolve(excluded: &str) -> PathBuf {
    let (folder, rest) = excluded.split_once(')').unwrap();
    let base = match folder {
        "$(KnownFolder:RoamingAppData" => ROAMING,
        "$(KnownFolder:LocalAppData" => LOCAL,
        _ => panic!("unexpected folder {excluded}"),
    };
    rest.split('\\')
        .filter(|s| !s.is_empty())
        .fold(PathBuf::from(base), |p, s| p.join(s))
}

#[test]
fn appdata_folders_are_unvirtualized_and_are_kabls() {
    let p = package();
    assert_eq!(
        p.one(&["Properties", "desktop6:FileSystemWriteVirtualization"])
            .text,
        "disabled"
    );
    let excluded: Vec<&str> = p
        .all(&[
            "Properties",
            "virtualization:FileSystemWriteVirtualization",
            "virtualization:ExcludedDirectories",
            "virtualization:ExcludedDirectory",
        ])
        .iter()
        .map(|e| e.text.as_str())
        .collect();
    assert_eq!(
        excluded,
        [
            r"$(KnownFolder:RoamingAppData)\kabl",
            r"$(KnownFolder:LocalAppData)\kabl",
        ]
    );
    let (roaming, local) = (resolve(excluded[0]), resolve(excluded[1]));
    assert_eq!(user_dir_in(Os::Windows, &windows_env), Ok(roaming.clone()));
    assert_eq!(config_dir_in(Os::Windows, &windows_env), Ok(roaming));
    let log = log_dir_in(Os::Windows, &windows_env).unwrap();
    assert!(
        log.starts_with(&local),
        "{} is outside {}",
        log.display(),
        local.display()
    );
}

fn png_size(path: &Path) -> (u32, u32) {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(b.len() >= 24, "{} is too short", path.display());
    assert_eq!(
        &b[..8],
        b"\x89PNG\r\n\x1a\n",
        "{} is not a PNG",
        path.display()
    );
    assert_eq!(&b[12..16], b"IHDR", "{}", path.display());
    let be = |r: std::ops::Range<usize>| u32::from_be_bytes(b[r].try_into().unwrap());
    (be(16..20), be(20..24))
}

#[test]
fn every_logo_exists_at_its_size() {
    let p = package();
    let visual = p.one(&["Applications", "Application", "uap:VisualElements"]);
    let logos = BTreeMap::from([
        (p.one(&["Properties", "Logo"]).text.as_str(), 50),
        (visual.attr("Square150x150Logo"), 150),
        (visual.attr("Square44x44Logo"), 44),
    ]);
    for (rel, side) in &logos {
        let file = rel.split('\\').fold(PathBuf::from(DIR), |p, s| p.join(s));
        assert_eq!(png_size(&file), (*side, *side), "{rel}");
    }
    let on_disk: BTreeSet<String> = std::fs::read_dir(Path::new(DIR).join("Assets"))
        .unwrap()
        .map(|e| format!(r"Assets\{}", e.unwrap().file_name().to_string_lossy()))
        .collect();
    let referenced: BTreeSet<String> = logos.keys().map(|k| k.to_string()).collect();
    assert_eq!(
        on_disk, referenced,
        "Assets/ holds exactly the referenced logos"
    );
}
