---
domain: history
audience: [chief, lead]
keywords: [README]
last-updated: 2026-03-01
---
# history/summaries/

CYCLE_END 완료 시 자동 생성되는 **사이클 압축 요약본** 디렉터리.

## 생성 조건

- CYCLE_END 승인 완료 후 백그라운드로 자동 실행
- `ANTHROPIC_API_KEY` 환경변수 설정 시 claude-haiku-4-5로 LLM 요약 생성
- API 키 없을 시 템플릿 기반 요약으로 폴백

## 파일 형식

```
{timestamp}-{work_id}-summary.md
```

예시: `20260223-161408312-work-fe12a3b5-1-summary.md`

## 활용 목적

plans / solutions / reviews 원본 파일은 상세하지만 문서 수가 늘수록 RAG 검색 노이즈가 증가한다.
요약본은 사이클당 **파일 1개**로 압축되어 검색 정밀도를 유지하는 역할을 한다.

- RAG 검색 시 `domain: history` 로 조회하면 summaries 파일이 우선 매칭됨
- 원본 plans/solutions/reviews는 참조용으로 보존
