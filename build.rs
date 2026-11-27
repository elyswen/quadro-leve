use std::{env, path::Path, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/quadro-leve.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("TARGET").is_ok_and(|t| t == "x86_64-pc-windows-gnu") {
        if let Ok(cmd) = env::var("WINDRES") {
            let root = env::var("CARGO_MANIFEST_DIR").unwrap();
            let out = env::var("OUT_DIR").unwrap();
            let rc = Path::new(&out).join("quadro-leve.rc");
            let obj = Path::new(&out).join("quadro-leve-resource.o");
            let icon = Path::new(&root).join("assets/quadro-leve.ico");
            std::fs::write(
                &rc,
                format!(
                    "1 ICON \"{}\"\n",
                    icon.display().to_string().replace('\\', "\\\\")
                ),
            )
            .unwrap();
            let result = Command::new(cmd)
                .args(["-O", "coff", "-i"])
                .arg(&rc)
                .arg("-o")
                .arg(&obj)
                .status()
                .expect("windres");
            assert!(result.success(), "windres failed");
            println!("cargo:rustc-link-arg-bin=quadro-leve={}", obj.display());
        }
    }
}
