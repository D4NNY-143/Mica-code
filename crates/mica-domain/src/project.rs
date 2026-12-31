use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::Session;

fn canonical_protected_root(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new("/")),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

fn ensure_separate_from_app_state(root: &Path, protected_roots: &[PathBuf]) -> Result<(), String> {
    for protected in protected_roots {
        let protected = canonical_protected_root(protected);
        if root.starts_with(&protected) || protected.starts_with(root) {
            return Err(format!(
                "Der Projektordner '{}' darf Mica-Konfiguration, Sitzungsdaten oder app-eigene Laufzeiten nicht enthalten oder darin liegen.",
                root.display()
            ));
        }
    }
    Ok(())
}

/// Adds the active runtime and, for a standard `tools` directory, its bundle
/// root to the paths that must remain separate from sandbox workspaces.
pub fn protect_runtime_tools(protected_roots: &mut Vec<PathBuf>, runtime_tools: &Path) {
    protected_roots.push(runtime_tools.to_path_buf());
    if runtime_tools.file_name().is_some_and(|name| name == "tools") {
        if let Some(bundle_root) = runtime_tools.parent() {
            protected_roots.push(bundle_root.to_path_buf());
        }
    }
}

pub fn existing_project_root(
    path: &Path,
    protected_roots: &[PathBuf],
) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Bitte einen Projektordner auswählen.".into());
    }
    let metadata = fs::metadata(path)
        .map_err(|error| format!("Projektordner '{}' ist nicht erreichbar: {error}", path.display()))?;
    if !metadata.is_dir() {
        return Err(format!("'{}' ist kein Ordner.", path.display()));
    }
    let canonical = dunce::canonicalize(path)
        .map_err(|error| format!("Projektordner '{}' konnte nicht aufgelöst werden: {error}", path.display()))?;
    ensure_separate_from_app_state(&canonical, protected_roots)?;
    Ok(canonical)
}

pub fn create_project_root(
    path: &Path,
    protected_roots: &[PathBuf],
) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Bitte einen Namen für den neuen Projektordner angeben.".into());
    }
    if path.exists() {
        return existing_project_root(path, protected_roots);
    }

    let mut ancestor = path.parent().ok_or_else(|| {
        "Für den neuen Projektordner wurde kein übergeordneter Ordner gefunden.".to_string()
    })?;
    while !ancestor.exists() {
        ancestor = ancestor.parent().ok_or_else(|| {
            "Für den neuen Projektordner wurde kein vorhandener übergeordneter Ordner gefunden."
                .to_string()
        })?;
    }
    let canonical_ancestor = dunce::canonicalize(ancestor).map_err(|error| {
        format!("Übergeordneter Ordner '{}' konnte nicht aufgelöst werden: {error}", ancestor.display())
    })?;
    let relative = path.strip_prefix(ancestor).map_err(|_| {
        "Der neue Projektordner konnte nicht relativ zu seinem übergeordneten Ordner aufgelöst werden."
            .to_string()
    })?;
    let prospective = normalize_lexical(&canonical_ancestor.join(relative));
    ensure_separate_from_app_state(&prospective, protected_roots)?;
    fs::create_dir_all(path)
        .map_err(|error| format!("Projektordner '{}' konnte nicht erstellt werden: {error}", path.display()))?;
    existing_project_root(path, protected_roots)
}

pub fn session_project_root(
    session: &Session,
    fallback: &Path,
    protected_roots: &[PathBuf],
) -> Result<PathBuf, String> {
    let Some(stored) = session.project_root.as_ref() else {
        return Ok(fallback.to_path_buf());
    };
    let canonical = existing_project_root(stored, protected_roots)?;
    if canonical != *stored {
        return Err(format!(
            "Der gespeicherte Projektordner '{}' wurde verändert oder verlinkt. Bitte wähle ihn erneut aus; es wurden keine Dateien in einem anderen Ordner verändert.",
            stored.display()
        ));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProviderKind;
    use uuid::Uuid;

    fn test_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!("mica-project-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn creates_and_resolves_a_project_without_touching_app_state() {
        let root = test_dir();
        let app_data = root.join("app-data");
        fs::create_dir_all(&app_data).unwrap();
        let protected = vec![app_data.clone()];
        let project = root.join("project");
        let created = create_project_root(&project, &protected).unwrap();
        assert!(created.is_dir());

        let mut session = Session::new(ProviderKind::LmStudio, "local");
        session.project_root = Some(created.clone());
        assert_eq!(
            session_project_root(&session, &root.join("fallback"), &protected).unwrap(),
            created
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_app_state_and_missing_or_replaced_roots() {
        let root = test_dir();
        let app_data = root.join("app-data");
        fs::create_dir_all(&app_data).unwrap();
        let protected = vec![app_data.clone()];
        assert!(existing_project_root(&app_data, &protected).is_err());
        assert!(existing_project_root(&root, &protected).is_err());

        let mut session = Session::new(ProviderKind::LmStudio, "local");
        session.project_root = Some(root.join("missing"));
        assert!(session_project_root(&session, &root, &protected).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_bundle_and_runtime_but_allows_a_separate_project() {
        let bundle = test_dir();
        let tools = bundle.join("tools");
        let inside = bundle.join("project");
        let separate = test_dir();
        fs::create_dir_all(&tools).unwrap();
        fs::create_dir_all(&inside).unwrap();
        let mut protected = Vec::new();
        protect_runtime_tools(&mut protected, &tools);

        assert!(existing_project_root(&bundle, &protected).is_err());
        assert!(existing_project_root(&tools, &protected).is_err());
        assert!(existing_project_root(&inside, &protected).is_err());
        assert!(existing_project_root(&separate, &protected).is_ok());

        fs::remove_dir_all(bundle).unwrap();
        fs::remove_dir_all(separate).unwrap();
    }
}
