---
domain: governance
audience: [chief, lead]
keywords: [policy,document,guideline,processing]
last-updated: 2026-03-01
---
# Policy Document Guideline Processing

## 목적

- WORK 산출물을 `knowledge-base` 정책 문서로 전환할 때, 작업기록과 재사용 지침을 분리하는 규칙을 정의한다.

## 분류 규칙

| 유형 | 저장 위치 | 설명 |
|---|---|---|
| 정책/지침형 | `operations/`, `technical/`, `governance/` | 사이클을 넘어 재사용 가능한 표준 절차/기준 |
| 작업기록형 | `history/` 또는 `.agentCompany/work/` | 특정 workId, 날짜, 담당자, 커밋 근거 중심 기록 |

## 정책 문서 작성 규칙

1. 문서 본문에 특정 `workId`, 개인 담당자, 시각, 단일 커밋 의존 내용을 고정값으로 두지 않는다.
2. 고정 날짜 대신 단계/체크포인트 템플릿을 사용한다.
3. 섹션은 `목적`, `적용 범위`, `절차/기준`, `검증 체크리스트` 중심으로 구성한다.
4. 승인 규칙과 금지 사항을 명시한다.
5. 실행 증빙이 필요하면 템플릿 형태(`pass/fail`, `<path>`, `<timestamp>`)로 표기한다.

## 지침 처리 규칙

1. WORK 산출물에서 정책 후보 문서를 추출한다.
2. 작업기록 필드(`workId`, `preparedAt`, 개인 owner`)를 템플릿 필드로 일반화한다.
3. 기존 정책 문서와 충돌하는 규칙은 `governance` 기준으로 우선 정렬한다.
4. 최종 문서를 `knowledge-base`에 반영하고 `index-manifest.yaml` 엔트리를 갱신한다.
5. `.agentCompany/knowledge-base`로 동기화 후 `ingest --domain <domain>`으로 재인덱싱한다.

## 반려 기준

- 정책 문서에 특정 workId 증빙 링크가 본문 핵심 규칙으로 남아 있는 경우
- 승인 우회나 수동 강제 변경을 유도하는 문구가 포함된 경우
- 검증 체크리스트 없이 선언형 문장만 나열된 경우

## 운영 절차

1. Draft 작성
2. Lead 리뷰
3. Chief 승인
4. KB 반영 + 인덱싱
5. 후속 사이클에서 재사용 여부 리뷰
