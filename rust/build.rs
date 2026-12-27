fn main(){
 println!("cargo:rerun-if-changed=assets/icon.ico");println!("cargo:rerun-if-changed=assets/app.rc");
 if !std::env::var("TARGET").unwrap_or_default().ends_with("windows-msvc"){return}
 let root=std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
 let res=std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("scyrox.res");
 let mut candidates=Vec::new();if let Some(p)=std::env::var_os("WindowsSdkDir"){let base=std::path::PathBuf::from(p).join("bin");if let Ok(rows)=std::fs::read_dir(base){for row in rows.flatten(){candidates.push(row.path().join("x64/rc.exe"));}}}
 if let Some(p)=std::env::var_os("ProgramFiles(x86)"){let base=std::path::PathBuf::from(p).join("Windows Kits/10/bin");if let Ok(rows)=std::fs::read_dir(base){for row in rows.flatten(){candidates.push(row.path().join("x64/rc.exe"));}}}
 candidates.sort();let rc=candidates.into_iter().rev().find(|p|p.is_file());
 if let Some(rc)=rc{let status=std::process::Command::new(rc).current_dir(root.join("assets")).arg("/nologo").arg("/fo").arg(&res).arg("app.rc").status();if status.is_ok_and(|s|s.success()){println!("cargo:rustc-link-arg={}",res.display());return;}}
 println!("cargo:warning=Windows resource compiler unavailable; building without icon.");
}