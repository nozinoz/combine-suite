//! A Traktor collection read into the same shape the other sources use (`mixxx_import::Mixxx`), so the Import page's options (copy the music
//! files, what to do with cues, grids, fields and lists already in Crate, which lists to bring) work for Traktor too. The file is only read.
use crate::mixxx_import::{List, Mixxx};
use crate::nml::map::PathMap;
use crate::nml::reader::{read_nml, traktor_to_windows, NmlNode, NodeKind};
use crate::nml::records::to_import_record;
use std::path::Path;

pub fn read(path: &Path, map: &PathMap) -> Result<Mixxx, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("could not open the file: {e}"))?;
    let mut out = Mixxx { label: "Traktor collection".into(), ..Default::default() };
    let (tree, rep) = read_nml(std::io::BufReader::with_capacity(1 << 20, f), |t| {
        let p = map.apply(&t.path).unwrap_or_else(|| t.path.clone());
        let found = Path::new(&p).exists();
        let mut r = to_import_record(&t, &p, found);
        // Traktor's MP3 timeline has a tag frame of silence in front: its cue and grid times move to Crate's (the option, on by default)
        crate::mp3_lead::correct(&mut r);
        out.tracks.push(r);
    });
    if let Some(e) = rep.error {
        if out.tracks.is_empty() {
            return Err(e);
        }
    }
    fn walk(nodes: &[NmlNode], map: &PathMap, out: &mut Vec<List>) {
        for n in nodes {
            if n.kind != NodeKind::Folder {
                out.push(List { name: n.name.clone(), paths: n.tracks.iter().map(|k| { let w = traktor_to_windows(k); map.apply(&w).unwrap_or(w) }).collect() });
            }
            walk(&n.children, map, out);
        }
    }
    walk(&tree, map, &mut out.playlists);
    out.nml_tree = tree;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imp_041_a_traktor_collection_reads_into_songs_lists_and_the_folder_tree() {
        let f = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        let m = read(&f, &PathMap::new()).unwrap();
        assert!(!m.tracks.is_empty());
        assert_eq!(m.label, "Traktor collection");
        assert!(!m.nml_tree.is_empty(), "the folder tree is kept");
        assert!(m.tracks.iter().all(|t| !t.path.is_empty()));
    }
}
