// Only advertise protocols for which all object/FD arguments can be relayed.
use std::{collections::BTreeMap, env, fs, path::Path};

fn scan(path: &Path, table: &mut BTreeMap<String, String>) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            scan(&entry.unwrap().path(), table)
        }
    } else if path.extension().is_some_and(|s| s == "xml") {
        let xml = fs::read_to_string(path).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        for i in doc.descendants().filter(|n| n.has_tag_name("interface")) {
            let name = i.attribute("name").unwrap();
            let version: u32 = i.attribute("version").unwrap().parse().unwrap();
            let mut groups = vec![];
            for tag in ["request", "event"] {
                let mut group = String::new();
                for msg in i.children().filter(|n| n.has_tag_name(tag)) {
                    group.push_str("&[");
                    for a in msg.children().filter(|n| n.has_tag_name("arg")) {
                        group.push_str(&match a.attribute("type").unwrap() {
                            "fd" => "Fd,".into(),
                            "new_id" => {
                                format!("New({:?}),", a.attribute("interface").unwrap_or(""))
                            }
                            "object" => "Obj,".into(),
                            "array" | "string" => "Bytes,".into(),
                            "uint" | "int" | "fixed" => "Word,".into(),
                            _ => panic!("unknown argument"),
                        });
                    }
                    group.push_str("],");
                }
                groups.push(format!("&[{group}]"));
            }
            table.insert(name.into(),format!("{name:?}=>Some(Interface {{name:{name:?},version:{version},requests:{},events:{}}}),",groups[0],groups[1]));
        }
    }
}

fn main() {
    let mut t = BTreeMap::new();
    for path in [
        "/usr/share/wayland/wayland.xml",
        "/usr/share/wayland-protocols/unstable",
        "/usr/share/wayland-protocols/staging",
        "/usr/share/wayland-protocols/stable",
    ] {
        println!("cargo:rerun-if-changed={path}");
        scan(Path::new(path), &mut t);
    }
    for key in [
        "ext_background_effect_manager_v1",
        "wp_alpha_modifier_v1",
        "xdg_toplevel",
    ] {
        assert!(t.contains_key(key));
    }
    let f = format!(
        "fn interface(s:&str)->Option<Interface>{{use Arg::*;match s{{{} _=>None}}}}",
        t.into_values().collect::<String>()
    );
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("interfaces.rs"),
        f,
    )
    .unwrap();
}
