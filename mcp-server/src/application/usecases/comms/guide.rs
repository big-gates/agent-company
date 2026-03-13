// ---------------------------------------------------------------------------
// GUIDE.md generator
// ---------------------------------------------------------------------------

/// Generate the GUIDE.md content that teaches agents how to write comms files.
pub(crate) fn generate_guide(dept_names: &[String]) -> String {
    let dept_list = if dept_names.is_empty() {
        "(no other departments yet)".to_string()
    } else {
        dept_names.join(", ")
    };

    format!(
        r#"# Comms Guide — 노드 간 소통 가이드

이 디렉토리는 프로젝트 내 노드(부서)들이 서로 정보를 공유하고 제안하는 공간이에요.

## 디렉토리 구조

```
nodes/
├── {{your-dept}}/
│   ├── share/       ← 다른 노드에 정보를 공유해요
│   ├── propose/     ← 다른 노드에 작업을 제안해요
│   ├── suggest/     ← 자기 부서에 개선을 제안해요
│   └── received/    ← 다른 노드가 보낸 제안 (시스템이 배달)
├── board/           ← 전체 공지
└── archive/         ← 처리 완료된 메시지
```

## 파일 작성 방법

마크다운 파일을 해당 폴더에 작성하면 돼요.
파일명 형식: `YYYYMMDD-HHMMSS-제목.md`

### 프론트매터 (필수)

```markdown
---
type: share | propose | suggest
targets: [{dept_list}]
impact: low | medium | high
---

## 제목을 여기에 작성해요

본문 내용을 자유롭게 작성해요.
변경한 파일, 이유, 영향 범위 등을 포함하면 좋아요.
```

## 각 타입 설명

### share — 정보 공유

다른 노드에 알려야 할 변경사항이 있을 때 사용해요.
- API 인터페이스 변경
- 스키마/모델 변경
- 공유 설정 변경

### propose — 작업 제안

다른 노드에서 해야 할 작업이 있을 때 사용해요.
- "API 응답 타입이 변경되었으니 프론트엔드 타입을 업데이트해주세요"
- "새 테이블이 추가되었으니 마이그레이션을 확인해주세요"

### suggest — 자기 개선 제안

자기 부서에서 개선할 점을 발견했을 때 사용해요.
- 테스트 커버리지 보강
- 코드 리팩토링 필요
- 문서화 필요

## 프로젝트 내 노드 목록

{dept_list}

## 주의사항

- `received/` 폴더에는 직접 파일을 작성하지 마세요. 시스템이 자동으로 배달해요.
- `archive/` 폴더의 파일은 수정하지 마세요. 이력 보관용이에요.
- `targets`에는 정확한 부서 이름을 사용해요.
"#,
        dept_list = dept_list,
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_contains_dept_names() {
        let guide = generate_guide(&["backend".into(), "frontend".into()]);
        assert!(guide.contains("backend, frontend"));
        assert!(guide.contains("share"));
        assert!(guide.contains("propose"));
        assert!(guide.contains("suggest"));
    }

    #[test]
    fn guide_handles_empty_depts() {
        let guide = generate_guide(&[]);
        assert!(guide.contains("no other departments yet"));
    }
}
