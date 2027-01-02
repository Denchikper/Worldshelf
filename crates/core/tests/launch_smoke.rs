use std::{
    fs,
    io::{Read, Write},
    process::Command,
};
use worldshelf_core::launch;

#[test]
#[ignore = "requires JDK 17 with javac and jar on PATH"]
fn start_stop_resume() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("archive");
    let server = root.join("servers/demo");
    let source = server.join("server");
    fs::create_dir_all(source.join("world"))?;
    fs::write(
        server.join("server.json"),
        r#"{"name":"demo","java":17,"id":"one"}"#,
    )?;
    fs::write(source.join("world/data"), "archive")?;
    fs::write(
        tmp.path().join("Demo.java"),
        r#"
        import java.nio.file.*;
        public class Demo {
            public static void main(String[] args) throws Exception {
                if (args[0].equals("forge") && !Boolean.getBoolean("worldshelf.test")) throw new Exception();
                if (!args[args.length - 1].equals("nogui")) throw new Exception();
                if (!Files.readString(Path.of("eula.txt")).contains("eula=true")) throw new Exception();
                var input = new java.util.Scanner(System.in);
                if (!input.nextLine().equals("list")) throw new Exception();
                System.out.println("There are 0 of a max of 20 players online");
                if (!input.nextLine().equals("stop")) throw new Exception();
                System.err.println("Stopping server");
                Files.writeString(Path.of("world/data"), "+", StandardOpenOption.APPEND);
            }
        }
    "#,
    )?;
    assert!(Command::new("javac")
        .current_dir(tmp.path())
        .args(["--release", "17", "Demo.java"])
        .status()?
        .success());
    assert!(Command::new("jar")
        .current_dir(tmp.path())
        .args([
            "cfe",
            "archive/servers/demo/server/server.jar",
            "Demo",
            "Demo.class"
        ])
        .status()?
        .success());
    let folder = source.join("libraries/net/minecraftforge/forge/1.20.1-47.2.0");
    fs::create_dir_all(&folder)?;
    fs::write(source.join("run.sh"), "java @user_jvm_args.txt @libraries/net/minecraftforge/forge/1.20.1-47.2.0/unix_args.txt \"$@\"\nexit 1")?;
    fs::write(source.join("user_jvm_args.txt"), "-Dworldshelf.test=true")?;
    for name in ["unix_args.txt", "win_args.txt"] {
        fs::write(folder.join(name), "-cp server.jar Demo forge")?;
    }
    for launcher in ["server.jar", "run.sh"] {
        let (mut process, mut log) = launch::start_with_log(&root, "demo", launcher, true, false)?;
        process.stdin.take().unwrap().write_all(b"list\nstop\n")?;
        assert!(process.wait()?.success());
        let mut output = String::new();
        log.read_to_string(&mut output)?;
        assert!(output.contains("There are 0 of a max of 20 players online"));
        assert!(output.contains("Stopping server"));
        assert_eq!(launch::read_log(&root, "demo")?, output);
    }
    assert_eq!(
        fs::read_to_string(tmp.path().join("runs/demo/world/data"))?,
        "archive++"
    );
    assert_eq!(fs::read_to_string(source.join("world/data"))?, "archive");
    assert!(!source.join("eula.txt").exists());
    Ok(())
}

#[test]
fn import_forge_without_root_jar() -> anyhow::Result<()> {
    use worldshelf_core::import::{import, ImportOptions};
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("archive");
    let source = temp.path().join("pack");
    let folder = source.join("libraries/net/minecraftforge/forge/1.20.1-47.2.0");
    fs::create_dir_all(&folder)?;
    fs::write(source.join("run.bat"), "@echo off\r\njava @user_jvm_args.txt @libraries/net/minecraftforge/forge/1.20.1-47.2.0/win_args.txt %*\r\npause")?;
    fs::write(source.join("user_jvm_args.txt"), "")?;
    let report = import(&source, &root, &ImportOptions::default())?;
    let info = launch::inspect(&root, &report.slug)?;
    assert_eq!(info.java, 17);
    assert_eq!(info.launchers, ["run.bat"]);
    let err = launch::start(&root, &report.slug, "run.bat", true, false).unwrap_err();
    assert!(err.to_string().contains(if cfg!(windows) {
        "win_args.txt"
    } else {
        "unix_args.txt"
    }));
    assert!(!info.directory.exists());
    Ok(())
}
