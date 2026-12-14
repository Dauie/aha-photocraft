//! Linked smart objects of a moved project are found below the document's folder (#6608).
use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartObject, SmartSource};
use photocraft_engine::link_find::{moved_links, relink};
use photocraft_geom::Affine;

fn linked(doc: &mut Document, path: &str) -> LayerId {
    let l = Layer::new("link", LayerContent::Smart(SmartObject::new(SmartSource::Linked { path: path.into() }, Affine::IDENTITY, None)));
    doc.insert_above(None, l)
}

fn path_of(doc: &Document, id: LayerId) -> String {
    match &doc.layer(id).map(|l| &l.content) {
        Some(LayerContent::Smart(SmartObject { source: SmartSource::Linked { path }, .. })) => path.clone(),
        _ => String::new(),
    }
}

#[test]
fn links_of_a_moved_project_are_found_below_its_folder() {
    let root = std::env::temp_dir().join(format!("pc-link-find-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let project = root.join("renamed project");
    std::fs::create_dir_all(project.join("art")).unwrap();
    std::fs::write(project.join("art").join("logo.png"), b"x").unwrap();
    std::fs::write(project.join("logo.png"), b"x").unwrap();
    std::fs::write(project.join("photo.jpg"), b"x").unwrap();
    std::fs::write(root.join("secret.png"), b"x").unwrap();
    let here = project.join("here.png");
    std::fs::write(&here, b"x").unwrap();
    let doc_path = project.join("design.pcraft");

    let mut doc = Document::new("design", photocraft_doc::Size::new(4, 4), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
    let unix = linked(&mut doc, "/old/project/art/logo.png");
    let windows = linked(&mut doc, r"C:\Users\me\project\art\logo.png");
    let flat = linked(&mut doc, "/old/project/photos/photo.jpg");
    let present = linked(&mut doc, here.to_str().unwrap());
    let missing = linked(&mut doc, "/old/project/art/gone.png");
    let escape = linked(&mut doc, "/old/project/../secret.png");
    let uuid = linked(&mut doc, "");

    let found = moved_links(&doc, doc_path.to_str().unwrap());
    assert_eq!(relink(&mut doc, &found), 3, "{found:?}");
    let art = project.join("art").join("logo.png");
    assert_eq!(path_of(&doc, unix), art.to_str().unwrap(), "the most specific match wins over <folder>/logo.png");
    assert_eq!(path_of(&doc, windows), art.to_str().unwrap(), "a path written on Windows matches too");
    assert_eq!(path_of(&doc, flat), project.join("photo.jpg").to_str().unwrap(), "a file beside the document");
    assert_eq!(path_of(&doc, present), here.to_str().unwrap(), "a link whose file is there is left alone");
    assert_eq!(path_of(&doc, missing), "/old/project/art/gone.png", "nothing found: the link stays as it was");
    assert_eq!(path_of(&doc, escape), "/old/project/../secret.png", "`..` is never followed");
    assert_eq!(path_of(&doc, uuid), "");
    let _ = std::fs::remove_dir_all(&root);
}

/// File › Open of a moved .pcraft (engine and CLI): its links point at the files again, and
/// the document isn't marked modified.
#[test]
fn opening_a_moved_document_relinks_it() {
    let root = std::env::temp_dir().join(format!("pc-link-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("moved").join("art")).unwrap();
    let mut s = photocraft_engine::Session::new();
    let mut doc = Document::new("design", photocraft_doc::Size::new(4, 4), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
    let png = photocraft_io::export(&doc, "logo.png", &Default::default()).unwrap().bytes;
    std::fs::write(root.join("moved").join("art").join("logo.png"), &png).unwrap();
    let id = linked(&mut doc, "/old/place/art/logo.png");
    let bytes = photocraft_io::export(&doc, "design.pcraft", &Default::default()).unwrap().bytes;
    let doc_path = root.join("moved").join("design.pcraft");
    photocraft_engine::file_cmds::open_bytes_as(&mut s, "design.pcraft", &bytes, None, Some(doc_path.to_str().unwrap().into())).unwrap();
    let st = s.active().unwrap();
    assert_eq!(path_of(&st.doc, id), root.join("moved").join("art").join("logo.png").to_str().unwrap());
    assert!(!st.is_dirty());
    let _ = std::fs::remove_dir_all(&root);
}
