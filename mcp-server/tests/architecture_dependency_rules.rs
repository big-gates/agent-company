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

fn assert_contains_any(source: &str, required_tokens: &[String], violation_message: &str) {
    assert!(
        required_tokens.iter().any(|token| source.contains(token)),
        "{violation_message}: 허용 토큰 {:?} 중 어느 것도 발견되지 않음",
        required_tokens
    );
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
fn inbound_adapters_reuse_application_error_code_catalog() {
    let root = manifest_dir().join("src/adapters/inbound");
    assert_forbidden_dependencies(
        &root,
        &[
            "\"VALIDATION_ERROR\"",
            "\"FORBIDDEN\"",
            "\"NOT_FOUND\"",
            "\"INTERNAL_ERROR\"",
        ],
    );

    let http_path = manifest_dir().join("src/adapters/inbound/http/mod.rs");
    let http_source = match fs::read_to_string(&http_path) {
        Ok(source) => source,
        Err(error) => panic!("소스 읽기 실패 ({}): {error}", relative_path(&http_path)),
    };
    assert!(
        http_source.contains("self.source.error_code()"),
        "inbound/http는 ApplicationError::error_code()를 통해 표준 코드만 사용해야 함"
    );

    let ws_path = manifest_dir().join("src/adapters/inbound/websocket/mod.rs");
    let ws_source = match fs::read_to_string(&ws_path) {
        Ok(source) => source,
        Err(error) => panic!("소스 읽기 실패 ({}): {error}", relative_path(&ws_path)),
    };
    assert!(
        ws_source.contains("error.error_code()"),
        "inbound/websocket은 ApplicationError::error_code()를 통해 표준 코드만 사용해야 함"
    );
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
        "pub(crate) mod directive_contract;",
        "pub(crate) mod directive_lifecycle;",
        "pub(crate) mod member_scoring;",
        "pub(crate) mod task_lifecycle;",
    ] {
        assert!(
            !source.contains(forbidden),
            "bounded_contexts 모듈 노출 위반: `{forbidden}`"
        );
    }

    for module_name in [
        "directive_contract",
        "directive_lifecycle",
        "member_scoring",
        "task_lifecycle",
    ] {
        let required_tokens = vec![
            format!("pub(super) mod {module_name};"),
            format!("pub(in crate::application::usecases::runtime_control) mod {module_name};"),
        ];
        assert_contains_any(
            &source,
            &required_tokens,
            &format!("bounded_contexts 내부 경계 누락(mod): `{module_name}`"),
        );
    }

    for forbidden in [
        "pub use directive_contract::",
        "pub use directive_lifecycle::",
        "pub use member_scoring::",
        "pub use task_lifecycle::",
    ] {
        assert!(
            !source.contains(forbidden),
            "bounded_contexts 파사드 노출 위반(use): `{forbidden}`"
        );
    }

    let required_export_tokens = vec![
        "pub(super) use".to_string(),
        "pub(in crate::application::usecases::runtime_control) use".to_string(),
    ];
    assert_contains_any(
        &source,
        &required_export_tokens,
        "bounded_contexts 내부 경계 누락(use)",
    );
}

#[test]
fn runtime_control_bounded_context_modules_do_not_depend_on_outer_layers() {
    let root = manifest_dir().join("src/application/usecases/runtime_control/bounded_contexts");
    assert_forbidden_dependencies(&root, &["crate::adapters::", "crate::infrastructure::"]);
}

#[test]
fn runtime_control_orchestrator_imports_bounded_contexts_via_facade_only() {
    let path = manifest_dir().join("src/application/usecases/runtime_control.rs");
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) => panic!("소스 읽기 실패 ({}): {error}", relative_path(&path)),
    };

    for forbidden in [
        "self::bounded_contexts::directive_contract::",
        "self::bounded_contexts::directive_lifecycle::",
        "self::bounded_contexts::member_scoring::",
        "self::bounded_contexts::task_lifecycle::",
    ] {
        assert!(
            !source.contains(forbidden),
            "runtime_control 파사드 우회 의존성 발견: `{forbidden}`"
        );
    }
}
