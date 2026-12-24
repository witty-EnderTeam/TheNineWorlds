use std::collections::HashMap;
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct Declaration {
    crate_dir: PathBuf,
    file: PathBuf,
    line: usize,
    namespace: String,
    path: String,
    name: String,
    id: String,
    type_name: String,
    module_path: String,
}

/// Scans workspace sources for `stable_object!` declarations, validates every
/// ID, and writes `stable_ids.rs` into this crate's `OUT_DIR`.
///
/// Build fails when a declaration is missing a namespace or path, has an
/// invalid or duplicate ID, or does not derive `Component`.
pub fn generate() {
    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is not set"),
    );
    let workspace_root = find_workspace_root(&manifest_dir);
    let manifest_dir = fs::canonicalize(&manifest_dir).unwrap_or(manifest_dir);

    println!(
        "cargo:rerun-if-changed={}",
        workspace_root.join("crates").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        workspace_root.join("apps").display()
    );

    let mut declarations = Vec::new();
    for crate_dir in collect_crate_dirs(&workspace_root) {
        if crate_package_name(&crate_dir).as_deref() == Some("nw-stable-id-build") {
            continue;
        }
        let src = crate_dir.join("src");
        let mut files = Vec::new();
        collect_rs_files(&src, &mut files);
        files.sort();
        let canonical_crate = fs::canonicalize(&crate_dir).unwrap_or(crate_dir.clone());
        for file in files {
            let Ok(source) = fs::read_to_string(&file) else {
                continue;
            };
            for (start, body) in macro_bodies(&source) {
                let line = source[..start].matches('\n').count() + 1;
                declarations.push(parse_declaration(
                    &body,
                    &file,
                    line,
                    &canonical_crate,
                    &src,
                ));
            }
        }
    }

    if let Err(message) = check_duplicates(&declarations) {
        panic!("{message}");
    }

    let mut current: Vec<&Declaration> = declarations
        .iter()
        .filter(|declaration| declaration.crate_dir == manifest_dir)
        .collect();
    current.sort_by(|left, right| left.id.cmp(&right.id));

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is not set"));
    fs::write(out_dir.join("stable_ids.rs"), render(&current))
        .expect("could not write generated stable_ids.rs");
}

fn find_workspace_root(start: &Path) -> PathBuf {
    let mut current = Some(start);
    while let Some(dir) = current {
        let manifest = dir.join("Cargo.toml");
        if let Ok(contents) = fs::read_to_string(&manifest)
            && contents.contains("[workspace]")
        {
            return dir.to_path_buf();
        }
        current = dir.parent();
    }
    start.to_path_buf()
}

fn collect_crate_dirs(root: &Path) -> Vec<PathBuf> {
    let mut crates = Vec::new();
    for group in ["crates", "apps"] {
        let base = root.join(group);
        if base.is_dir() {
            walk_crates(&base, &mut crates);
        }
    }
    crates
}

fn walk_crates(dir: &Path, crates: &mut Vec<PathBuf>) {
    let name = dir.file_name().and_then(|name| name.to_str()).unwrap_or("");
    if matches!(name, "target" | ".git" | "node_modules") {
        return;
    }
    if dir.join("Cargo.toml").is_file() && dir.join("src").is_dir() {
        crates.push(dir.to_path_buf());
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_crates(&path, crates);
        }
    }
}

fn crate_package_name(crate_dir: &Path) -> Option<String> {
    let contents = fs::read_to_string(crate_dir.join("Cargo.toml")).ok()?;
    for line in contents.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("name") {
            let value = value.trim_start().strip_prefix('=')?.trim();
            return Some(value.trim_matches('"').to_owned());
        }
    }
    None
}

fn collect_rs_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, files);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

/// Finds `stable_object! { ... }` bodies. Comments and string literals are
/// skipped, so documentation and ordinary code do not count as declarations.
fn macro_bodies(source: &str) -> Vec<(usize, String)> {
    let bytes = source.as_bytes();
    let mut bodies = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if is_line_comment(bytes, i) {
            i = skip_line_comment(bytes, i + 2);
        } else if is_block_comment(bytes, i) {
            i = skip_block_comment(bytes, i + 2);
        } else if bytes[i] == b'"' {
            i = skip_string(bytes, i + 1);
        } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &source[start..i] == "stable_object" {
                let mut cursor = skip_ws_and_comments(bytes, i);
                if cursor < bytes.len() && bytes[cursor] == b'!' {
                    cursor = skip_ws_and_comments(bytes, cursor + 1);
                    if cursor < bytes.len() && bytes[cursor] == b'{' {
                        let (end, body) = take_braced(source, cursor + 1);
                        bodies.push((start, body));
                        i = end;
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    bodies
}

fn is_line_comment(bytes: &[u8], i: usize) -> bool {
    i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/'
}

fn is_block_comment(bytes: &[u8], i: usize) -> bool {
    i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*'
}

fn skip_line_comment(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_block_comment(bytes: &[u8], mut i: usize) -> usize {
    while i + 1 < bytes.len() {
        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            return i + 2;
        }
        i += 1;
    }
    bytes.len()
}

fn skip_string(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
        } else if bytes[i] == b'"' {
            return i + 1;
        } else {
            i += 1;
        }
    }
    bytes.len()
}

fn skip_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if is_line_comment(bytes, i) {
            i = skip_line_comment(bytes, i + 2);
        } else if is_block_comment(bytes, i) {
            i = skip_block_comment(bytes, i + 2);
        } else {
            return i;
        }
    }
}

fn take_braced(source: &str, start: usize) -> (usize, String) {
    let bytes = source.as_bytes();
    let mut depth = 1usize;
    let mut i = start;
    while i < bytes.len() {
        if is_line_comment(bytes, i) {
            i = skip_line_comment(bytes, i + 2);
        } else if is_block_comment(bytes, i) {
            i = skip_block_comment(bytes, i + 2);
        } else if bytes[i] == b'"' {
            i = skip_string(bytes, i + 1);
        } else {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return (i + 1, source[start..i].to_owned());
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    panic!("stable_object! block is not closed");
}

enum Token {
    Ident(String),
    Str(String),
    Eq,
}

fn tokenize(body: &str) -> Vec<Token> {
    let bytes = body.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if is_line_comment(bytes, i) {
            i = skip_line_comment(bytes, i + 2);
        } else if is_block_comment(bytes, i) {
            i = skip_block_comment(bytes, i + 2);
        } else if bytes[i] == b'"' {
            let start = i + 1;
            let end = skip_string(bytes, start);
            let text = &body[start..end.saturating_sub(1)];
            tokens.push(Token::Str(text.replace("\\\"", "\"").replace("\\\\", "\\")));
            i = end;
        } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(Token::Ident(body[start..i].to_owned()));
        } else if bytes[i] == b'=' {
            tokens.push(Token::Eq);
            i += 1;
        } else {
            i += 1;
        }
    }
    tokens
}

fn parse_declaration(
    body: &str,
    file: &Path,
    line: usize,
    crate_dir: &Path,
    src: &Path,
) -> Declaration {
    match parse_declaration_fields(body) {
        Ok(parsed) => Declaration {
            crate_dir: crate_dir.to_path_buf(),
            file: file.to_path_buf(),
            line,
            namespace: parsed.namespace,
            path: parsed.path,
            name: parsed.name,
            id: parsed.id,
            type_name: parsed.type_name,
            module_path: module_path(file, src),
        },
        Err(message) => fail(file, line, message),
    }
}

#[derive(Debug)]
struct ParsedDeclaration {
    namespace: String,
    path: String,
    name: String,
    id: String,
    type_name: String,
}

fn parse_declaration_fields(body: &str) -> Result<ParsedDeclaration, String> {
    let tokens = tokenize(body);
    let mut struct_name = None;
    let mut namespace = None;
    let mut explicit_path = None;
    let mut explicit_name = None;
    let mut has_component = false;

    let mut i = 0;
    while i < tokens.len() {
        if let Token::Ident(word) = &tokens[i] {
            match word.as_str() {
                "Component" => has_component = true,
                "struct" => {
                    if let Some(Token::Ident(name)) = tokens.get(i + 1) {
                        struct_name = Some(name.clone());
                    }
                }
                "namespace" if matches!(tokens.get(i + 1), Some(Token::Eq)) => {
                    if let Some(Token::Str(value)) = tokens.get(i + 2) {
                        namespace = Some(value.clone());
                    }
                }
                "path" if matches!(tokens.get(i + 1), Some(Token::Eq)) => {
                    if let Some(Token::Str(value)) = tokens.get(i + 2) {
                        explicit_path = Some(value.clone());
                    }
                }
                "name" if matches!(tokens.get(i + 1), Some(Token::Eq)) => {
                    if let Some(Token::Str(value)) = tokens.get(i + 2) {
                        explicit_name = Some(value.clone());
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }

    let Some(type_name) = struct_name else {
        return Err("stable_object! needs one `struct <Name>;`".to_owned());
    };
    let Some(namespace) = namespace else {
        return Err(format!(
            "stable object `{type_name}` has no `namespace = \"...\"`"
        ));
    };
    let Some(path) = explicit_path else {
        return Err(format!(
            "stable object `{type_name}` has no `path = \"...\"`"
        ));
    };
    if !has_component {
        return Err(format!("stable object `{type_name}` must derive Component"));
    }
    if !is_valid_namespace(&namespace) {
        return Err(format!(
            "namespace `{namespace}` for `{type_name}` must be snake_case"
        ));
    }

    let inferred = pascal_to_snake(&type_name);
    let name = explicit_name.unwrap_or_else(|| inferred.clone());
    if !is_snake_case(&name) {
        return Err(format!("name `{name}` for `{type_name}` must be snake_case"));
    }
    let mut segments: Vec<String> = Vec::new();
    for segment in path.split("::") {
        if !is_snake_case(segment) {
            return Err(format!(
                "path segment `{segment}` for `{type_name}` must be snake_case"
            ));
        }
        segments.push(segment.to_owned());
    }
    if segments.is_empty() {
        return Err(format!(
            "path for `{type_name}` must have at least one segment"
        ));
    }
    let last = segments.last_mut().expect("segments is not empty");
    if *last == inferred || *last == name {
        *last = name.clone();
    } else {
        segments.push(name.clone());
    }
    if segments.len() < 2 {
        return Err(format!(
            "path for `{type_name}` must be `type::object_id` or deeper"
        ));
    }

    let path = segments.join("::");
    let id = format!("{namespace}::{path}");

    Ok(ParsedDeclaration {
        namespace,
        path,
        name,
        id,
        type_name,
    })
}

fn check_duplicates(declarations: &[Declaration]) -> Result<(), String> {
    let mut seen: HashMap<&str, (&Path, usize)> = HashMap::new();
    for declaration in declarations {
        if let Some((previous_file, previous_line)) = seen.insert(
            declaration.id.as_str(),
            (&declaration.file, declaration.line),
        ) {
            return Err(format!(
                "duplicate stable ID '{}': declared at {}:{} and again at {}:{}",
                declaration.id,
                previous_file.display(),
                previous_line,
                declaration.file.display(),
                declaration.line
            ));
        }
    }
    Ok(())
}

fn fail(file: &Path, line: usize, message: impl fmt::Display) -> ! {
    panic!(
        "stable ID check failed at {}:{}: {}",
        file.display(),
        line,
        message
    );
}

fn module_path(file: &Path, src: &Path) -> String {
    let relative = file.strip_prefix(src).unwrap_or(file);
    let components: Vec<_> = relative.components().collect();
    let mut parts = Vec::new();
    for (index, component) in components.iter().enumerate() {
        let part = component.as_os_str().to_string_lossy();
        let text: &str = part.as_ref();
        let last = index + 1 == components.len();
        let clean = if last {
            text.strip_suffix(".rs").unwrap_or(text)
        } else {
            text
        };
        if last && matches!(clean, "lib" | "main" | "mod") {
            continue;
        }
        parts.push(clean.to_owned());
    }
    if parts.is_empty() {
        "crate".to_owned()
    } else {
        format!("crate::{}", parts.join("::"))
    }
}

fn pascal_to_snake(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::new();
    for (index, &character) in chars.iter().enumerate() {
        if character.is_ascii_uppercase() {
            let previous = index.checked_sub(1).map(|position| chars[position]);
            let next = chars.get(index + 1).copied();
            if let Some(previous) = previous {
                let boundary = previous.is_ascii_lowercase()
                    || previous.is_ascii_digit()
                    || (previous.is_ascii_uppercase()
                        && next.is_some_and(|next| next.is_ascii_lowercase()));
                if boundary && !out.ends_with('_') {
                    out.push('_');
                }
            }
            out.push(character.to_ascii_lowercase());
        } else {
            out.push(character);
        }
    }
    out
}

fn is_valid_namespace(namespace: &str) -> bool {
    is_snake_case(namespace)
}

fn is_snake_case(value: &str) -> bool {
    let mut bytes = value.bytes();
    match bytes.next() {
        Some(byte) if byte.is_ascii_lowercase() => {}
        _ => return false,
    }
    let mut previous_was_underscore = false;
    for byte in bytes {
        if byte == b'_' {
            if previous_was_underscore {
                return false;
            }
            previous_was_underscore = true;
        } else if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
            previous_was_underscore = false;
        } else {
            return false;
        }
    }
    !previous_was_underscore
}

fn render(declarations: &[&Declaration]) -> String {
    let mut code = String::new();
    code.push_str("// @generated by nw-stable-id-build. Do not edit.\n\n");
    code.push_str("pub const STABLE_OBJECTS: &[::nw_core::StableObjectDef] = &[\n");
    for declaration in declarations {
        code.push_str(&format!(
            "    ::nw_core::StableObjectDef {{ namespace: \"{}\", path: \"{}\", name: \"{}\", id: \"{}\", type_name: \"{}\" }},\n",
            declaration.namespace,
            declaration.path,
            declaration.name,
            declaration.id,
            declaration.type_name
        ));
    }
    code.push_str("];\n\n");

    for declaration in declarations {
        let path = format!("{}::{}", declaration.module_path, declaration.type_name);
        code.push_str(&format!(
            "impl ::nw_core::StableObject for {path} {{\n    const NAMESPACE: &'static str = \"{}\";\n    const PATH: &'static str = \"{}\";\n    const NAME: &'static str = \"{}\";\n    const ID: &'static str = \"{}\";\n}}\n\n",
            declaration.namespace,
            declaration.path,
            declaration.name,
            declaration.id
        ));
    }

    code.push_str("pub struct StableObjectIdsPlugin;\n\n");
    code.push_str("impl ::bevy::prelude::Plugin for StableObjectIdsPlugin {\n");
    code.push_str("    fn build(&self, app: &mut ::bevy::prelude::App) {\n");
    code.push_str("        ::nw_core::register_stable_objects(app, STABLE_OBJECTS);\n");
    for declaration in declarations {
        let path = format!("{}::{}", declaration.module_path, declaration.type_name);
        code.push_str(&format!(
            "        ::nw_core::register_stable_object_type::<{path}>(app);\n"
        ));
    }
    code.push_str("    }\n}\n");
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(body: &str) -> Result<ParsedDeclaration, String> {
        parse_declaration_fields(body)
    }

    fn declaration(id: &str, file: &str, line: usize) -> Declaration {
        Declaration {
            crate_dir: PathBuf::from("crate"),
            file: PathBuf::from(file),
            line,
            namespace: "tnw".to_owned(),
            path: "midgard::entities::water_plane".to_owned(),
            name: "water_plane".to_owned(),
            id: id.to_owned(),
            type_name: "WaterPlane".to_owned(),
            module_path: "crate".to_owned(),
        }
    }

    #[test]
    fn infers_snake_case_names() {
        assert_eq!(pascal_to_snake("WaterPlane"), "water_plane");
        assert_eq!(pascal_to_snake("PlayerModelRoot"), "player_model_root");
        assert_eq!(pascal_to_snake("ModMenuOverlay"), "mod_menu_overlay");
        assert_eq!(pascal_to_snake("HTTPRequest"), "http_request");
        assert_eq!(pascal_to_snake("Boss1"), "boss1");
    }

    #[test]
    fn validates_namespaces_and_paths() {
        assert!(is_valid_namespace("tnw"));
        assert!(is_valid_namespace("core"));
        assert!(is_valid_namespace("my_mod"));
        assert!(!is_valid_namespace(""));
        assert!(!is_valid_namespace("TNW"));
        assert!(!is_valid_namespace("tnw/extra"));
        assert!(!is_valid_namespace("mod/example_mod"));
        assert!(!is_valid_namespace("tnw-extra"));
        assert!(!is_snake_case("WaterPlane"));
        assert!(!is_snake_case("water__plane"));
        assert!(!is_snake_case("_water"));
        assert!(!is_snake_case("water_"));
        assert!(is_snake_case("water_plane_2"));
    }

    #[test]
    fn builds_full_id_and_infers_name_from_struct() {
        let parsed = parse(
            r#"
            #[derive(Component)]
            pub struct WaterPlane;
            namespace = "tnw",
            path = "midgard::entities",
            "#,
        )
        .unwrap();
        assert_eq!(parsed.name, "water_plane");
        assert_eq!(parsed.path, "midgard::entities::water_plane");
        assert_eq!(parsed.id, "tnw::midgard::entities::water_plane");
    }

    #[test]
    fn accepts_path_that_already_ends_with_object_name() {
        let parsed = parse(
            r#"
            #[derive(Component)]
            pub struct WaterPlane;
            namespace = "tnw",
            path = "midgard::entities::water_plane",
            "#,
        )
        .unwrap();
        assert_eq!(parsed.id, "tnw::midgard::entities::water_plane");
    }

    #[test]
    fn explicit_name_overrides_inferred_name() {
        let parsed = parse(
            r#"
            #[derive(Component)]
            pub struct PlayerModelRoot;
            namespace = "tnw",
            path = "midgard::entities::player_model_root",
            name = "player",
            "#,
        )
        .unwrap();
        assert_eq!(parsed.name, "player");
        assert_eq!(parsed.id, "tnw::midgard::entities::player");
    }

    #[test]
    fn rejects_missing_namespace_path_and_component() {
        let missing_namespace = parse("struct WaterPlane; path = \"midgard::entities\";")
            .unwrap_err();
        assert!(missing_namespace.contains("namespace"));
        let missing_path = parse("struct WaterPlane; namespace = \"tnw\";")
            .unwrap_err();
        assert!(missing_path.contains("path"));
        let missing_component = parse(
            "struct WaterPlane; namespace = \"tnw\"; path = \"midgard::entities\";",
        )
        .unwrap_err();
        assert!(missing_component.contains("Component"));
    }

    #[test]
    fn rejects_invalid_namespace_path_and_shallow_path() {
        let derive = "#[derive(Component)]";
        let bad_namespace = parse(&format!(
            "{derive} struct WaterPlane; namespace = \"TNW\"; path = \"midgard::entities\";"
        ))
        .unwrap_err();
        assert!(bad_namespace.contains("namespace"));
        let bad_slash = parse(&format!(
            "{derive} struct WaterPlane; namespace = \"game/tnw\"; path = \"midgard::entities\";"
        ))
        .unwrap_err();
        assert!(bad_slash.contains("snake_case"));
        let bad_segment = parse(&format!(
            "{derive} struct WaterPlane; namespace = \"tnw\"; path = \"midgard::WaterPlane\";"
        ))
        .unwrap_err();
        assert!(bad_segment.contains("snake_case"));
        let shallow = parse(&format!(
            "{derive} struct WaterPlane; namespace = \"tnw\"; path = \"water_plane\";"
        ))
        .unwrap_err();
        assert!(shallow.contains("type::object_id"));
    }

    #[test]
    fn detects_duplicate_ids_across_files() {
        let declarations = vec![
            declaration("tnw::midgard::entities::water_plane", "a.rs", 3),
            declaration("tnw::midgard::entities::water_plane", "b.rs", 7),
        ];
        let error = check_duplicates(&declarations).unwrap_err();
        assert!(error.contains("duplicate stable ID"));
        assert!(error.contains("a.rs:3"));
        assert!(error.contains("b.rs:7"));
    }

    #[test]
    fn scanner_ignores_comments_and_strings() {
        let source = r#"
            // stable_object! { struct Fake; namespace = "tnw"; path = "a::b"; }
            const TEXT: &str = "stable_object! { struct Fake; }";
            nw_core::stable_object! {
                #[derive(Component)]
                pub struct Real;
                namespace = "tnw",
                path = "midgard::entities",
            }
        "#;
        let bodies = macro_bodies(source);
        assert_eq!(bodies.len(), 1);
        let parsed = parse(&bodies[0].1).unwrap();
        assert_eq!(parsed.type_name, "Real");
    }

    #[test]
    fn generates_registry_metadata_and_component_systems() {
        let declaration = declaration("tnw::midgard::entities::water_plane", "a.rs", 1);
        let code = render(&[&declaration]);
        assert!(code.contains("STABLE_OBJECTS"));
        assert!(code.contains("path: \"midgard::entities::water_plane\""));
        assert!(code.contains("const ID: &'static str = \"tnw::midgard::entities::water_plane\""));
        assert!(code.contains("register_stable_object_type::<crate::WaterPlane>"));
    }
}
