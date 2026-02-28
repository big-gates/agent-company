use std::{
    fs,
    path::{Path, PathBuf},
};

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn relative_path(path: &Path) -> String {
    let manifest = manifest_dir();
    match path.strip_prefix(&manifest) {
        Ok(relative) => relative.display().to_string(),
        Err(_) => path.display().to_string(),
    }
}

fn collect_rs_files(root: &Path) -> Vec<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    let mut files = Vec::new();

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) => panic!("디렉터리 읽기 실패 ({}): {error}", relative_path(&dir)),
        };

        for entry_result in entries {
            let entry = match entry_result {
                Ok(entry) => entry,
                Err(error) => panic!(
                    "디렉터리 엔트리 읽기 실패 ({}): {error}",
                    relative_path(&dir)
                ),
            };
            let path = entry.path();

            if path.is_dir() {
                stack.push(path);
                continue;
            }

            if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                files.push(path);
            }
        }
    }

    files.sort();
    files
}

fn assert_forbidden_dependencies(layer_root: &Path, forbidden_tokens: &[&str]) {
    for file in collect_rs_files(layer_root) {
        let source = match fs::read_to_string(&file) {
            Ok(source) => source,
            Err(error) => panic!("소스 읽기 실패 ({}): {error}", relative_path(&file)),
        };

        for token in forbidden_tokens {
            assert!(
                !source.contains(token),
                "아키텍처 의존성 위반: {} 에 금지 토큰 `{}` 발견",
                relative_path(&file),
                token
            );
        }
    }
}

#[test]
fn domain_layer_does_not_depend_on_outer_layers() {
    let root = manifest_dir().join("src/domain");
    assert_forbidden_dependencies(
        &root,
        &[
            "crate::application::",
            "crate::adapters::",
            "crate::infrastructure::",
        ],
    );
}

#[test]
fn application_layer_does_not_depend_on_adapters_or_infrastructure() {
    let root = manifest_dir().join("src/application");
    assert_forbidden_dependencies(&root, &["crate::adapters::", "crate::infrastructure::"]);
}

#[test]
fn outbound_adapters_do_not_call_usecase_layer_directly() {
    let root = manifest_dir().join("src/adapters/outbound");
    assert_forbidden_dependencies(&root, &["application::usecases::"]);
}

#[test]
fn runtime_control_bounded_context_exports_remain_internal() {
    let path =
        manifest_dir().join("src/application/usecases/runtime_control/bounded_contexts/mod.rs");
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) => panic!("소스 읽기 실패 ({}): {error}", relative_path(&path)),
    };

    for forbidden in [
        "pub mod directive_contract;",
        "pub mod directive_lifecycle;",
        "pub mod member_scoring;",
        "pub mod task_lifecycle;",
    ] {
        assert!(
            !source.contains(forbidden),
            "bounded_contexts 모듈 노출 위반: `{forbidden}`"
        );
    }

    for required in [
        "pub(super) mod directive_contract;",
        "pub(super) mod directive_lifecycle;",
        "pub(super) mod member_scoring;",
        "pub(super) mod task_lifecycle;",
    ] {
        assert!(
            source.contains(required),
            "bounded_contexts 내부 경계 누락: `{required}`"
        );
    }
}
