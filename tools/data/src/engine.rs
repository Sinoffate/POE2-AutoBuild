//! Packs the parts of Path of Building that calculate, for the `engine` crate.
//! The pictures and everything that goes online stay out. So do the libraries it only needs for that, which have licences of
//! their own. `engine/src/stand-ins.lua` stands in for them.

use crate::Source;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub const PARTS: [&str; 9] =
    ["/LICENSE.md", "/runtime/lua/xml.lua", "/src/*.lua", "/src/Classes/**/*.lua", "/src/Modules/**/*.lua", "/src/Data/**/*.lua", "/src/Assets/**/*.lua", "/src/TreeData/legion/*.lua", "/src/TreeData/*/tree.lua"];
/// These download updates or listen for a sign-in.
const LEFT_OUT: [&str; 4] = ["src/LaunchInstall.lua", "src/LaunchServer.lua", "src/UpdateApply.lua", "src/UpdateCheck.lua"];

fn collect(folder: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for f in fs::read_dir(folder)? {
        let p = f?.path();
        if p.is_dir() {
            collect(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "lua") {
            out.push(p);
        }
    }
    Ok(())
}

pub fn pack(source: &Source, to: &Path) -> Result<usize, String> {
    let say = |e: std::io::Error| e.to_string();
    let mut files = vec![];
    collect(&source.0.join("src"), &mut files).map_err(say)?;
    files.push(source.0.join("runtime/lua/xml.lua"));
    let newest = format!("src/TreeData/{}/", source.patch()?);
    let mut names: Vec<String> = files.iter().filter_map(|f| Some(f.strip_prefix(&source.0).ok()?.to_str()?.replace('\\', "/"))).collect();
    names.retain(|n| !LEFT_OUT.contains(&n.as_str()) && (!n.starts_with("src/TreeData/") || n.starts_with(&newest) || n.starts_with("src/TreeData/legion/")));
    names.sort(); // so that the same version always gives the same file
    let mut zip = ZipWriter::new(File::create(to).map_err(say)?);
    let how = SimpleFileOptions::default().compression_level(Some(9));
    for n in &names {
        zip.start_file(n, how).map_err(|e| e.to_string())?;
        zip.write_all(source.text(n)?.as_bytes()).map_err(say)?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(names.len())
}
