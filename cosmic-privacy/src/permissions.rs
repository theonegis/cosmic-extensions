// Only offer changes to existing per-application portal records. Never
// operate on the empty ID shared by unsandboxed processes.
use std::process::Command;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub table: String,
    pub resource: String,
    pub id: String,
    pub decision: String,
}
impl Grant {
    fn parse(line: &str) -> Option<Self> {
        let mut cols = line.split('\t');
        let (table, resource, id, decision) =
            (cols.next()?, cols.next()?, cols.next()?, cols.next()?);
        if !matches!(
            (table, resource),
            ("devices", "camera" | "microphone") | ("screenshot", "screenshot")
        ) || !matches!(decision, "yes" | "no" | "ask")
            || !id.contains('.')
            || id.starts_with('-')
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        {
            return None;
        }
        Some(Self {
            table: table.into(),
            resource: resource.into(),
            id: id.into(),
            decision: decision.into(),
        })
    }
    fn args(&self, choice: &str) -> Option<Vec<String>> {
        let cmd = match choice {
            "reset" => "permission-remove",
            "no" | "yes" => "permission-set",
            _ => return None,
        };
        let mut args = vec![
            cmd.to_owned(),
            self.table.clone(),
            self.resource.clone(),
            self.id.clone(),
        ];
        if choice != "reset" {
            args.push(choice.to_owned())
        }
        Some(args)
    }
    pub fn change(&self, choice: &str) -> Result<(), String> {
        if !list()?.contains(self) {
            return Err("授权已变化，请刷新".into());
        }
        let args = self.args(choice).ok_or("无效选项")?;
        let result = Command::new("/usr/bin/flatpak")
            .args(args)
            .output()
            .map_err(|_| "无法连接权限服务")?;
        if result.status.success() {
            Ok(())
        } else {
            Err("权限服务未接受更改".into())
        }
    }
}
pub fn list() -> Result<Vec<Grant>, String> {
    let mut grants = vec![];
    for table in ["devices", "screenshot"] {
        let output = Command::new("/usr/bin/flatpak")
            .env("LC_ALL", "C")
            .args(["permission-list", table])
            .output()
            .map_err(|_| "未安装 Flatpak")?;
        if !output.status.success() {
            return Err("无法读取 Portal 授权".into());
        }
        grants.extend(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(Grant::parse),
        );
    }
    Ok(grants)
}
#[test]
fn scoped_permission_actions() {
    let record = Grant::parse("devices\tcamera\torg.example.Test\tyes\t0x00").unwrap();
    assert_eq!(
        record.args("reset").unwrap(),
        ["permission-remove", "devices", "camera", "org.example.Test"]
    );
    assert_eq!(
        record.args("no").unwrap(),
        [
            "permission-set",
            "devices",
            "camera",
            "org.example.Test",
            "no"
        ]
    );
    assert!(Grant::parse("devices\tcamera\t\tyes").is_none());
    assert!(Grant::parse("devices\tcamera\t--bad.example\tyes").is_none());
    assert!(Grant::parse("other\tfile\torg.example.Test\tyes").is_none());
}
