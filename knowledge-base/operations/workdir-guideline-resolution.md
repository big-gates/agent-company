---
domain: operations
audience: [chief, lead, member]
keywords: [workdir,guideline,resolution]
last-updated: 2026-03-01
---
# 작업 디렉토리 지침 해석 표준

## 1) 목적

- 어떤 컴퓨터/어떤 경로에서 실행하든, 같은 입력이면 같은 결과를 보장한다.
- 런타임 지침 해석의 단일 SoT를 고정한다.

## 2) 런타임 SoT (Mandatory)

- 런타임 지침 SoT는 `WORK_DIR/.agentCompany/AGENTS.md` 단일 파일이다.
- 프로그램은 프로젝트 지침 해석 시 현재 저장소의 다른 문서를 자동 로드하지 않는다.
- `WORK_DIR/.agentCompany/AGENTS.md`가 없으면 즉시 실패(`BLOCKED`)한다.

## 3) 결정적 해석 절차

1. `WORK_DIR`를 절대경로로 정규화한다.
2. 초기화 시 원본 `knowledge-base/`를 `WORK_DIR/.agentCompany/docs`로 미러 복사하되 `AGENTS.md`는 제외한다.
3. 입력 파일 경로를 `realpath(WORK_DIR)/.agentCompany/AGENTS.md`로 확정한다.
4. UTF-8로 읽고 줄바꿈을 `\n`으로 정규화한다.
5. 파싱 실패/필수 항목 누락/중복 키는 즉시 실패로 처리한다.
6. 실패 원인을 로그에 남기고 실행을 중단한다.

## 4) 보안/정합성 규칙

- 상위 경로 탈출(`..`) 기반 파일 참조를 허용하지 않는다.
- 무음 fallback을 금지한다.
- 지침 해석 결과와 입력 파일 해시를 함께 로그에 남긴다.

## 5) 운영 점검

```bash
# 필수 파일 존재 확인
test -f "$WORK_DIR/.agentCompany/AGENTS.md"

# 해시 기록(예시)
shasum -a 256 "$WORK_DIR/.agentCompany/AGENTS.md"
```
