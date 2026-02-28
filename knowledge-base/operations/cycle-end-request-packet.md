---
domain: operations
audience: [chief, lead, member]
keywords: [cycle,end,request,packet]
last-updated: 2026-03-01
---
# CYCLE_END Request Packet

## 목적

- `COMPOUND -> CYCLE_END` 전환 시 chief/사용자 승인을 빠르게 판단할 수 있도록 요청 패킷 구성을 표준화한다.

## 적용 조건

- governed/silicon-valley 공통
- 최종 전환(`COMPOUND -> CYCLE_END`) 요청 시 필수

## 필수 포함 항목

1. 요청 메타
- `workId`
- `originWorkId`(있으면)
- 준비자/검토자
- 요청 시각

2. 승인 근거 요약
- COMPOUND 결론
- DoD 판정 요약
- 남은 리스크/완화 계획

3. 근거 링크 체인
- PLAN 핵심 문서
- WORK 실행 문서
- REVIEW 보고서
- COMPOUND 통합 문서

4. 커밋/버전 근거
- HEAD 커밋
- 관련 주요 커밋 목록

5. 승인 요청 질문
- 정책 위반 요소가 없는가
- 추가 작업 없이 종료 가능한가
- 사용자 승인 포인트가 명확한가

## 패킷 템플릿

```md
# CYCLE_END Request Packet
- workId: <work-id>
- originWorkId: <optional>
- preparedBy: <role>
- reviewedBy: <role>
- preparedAt: <timestamp>

## 승인 요청 결론
- 요청 상태: <ready | hold>
- 요약: <3줄 이내>

## 근거 링크 체인
- PLAN: <path>
- WORK: <path>
- REVIEW: <path>
- COMPOUND: <path>

## 커밋 근거
- HEAD: <hash>
- Related: <hash list>

## 잔여 리스크
- <risk-id>: <mitigation>
```

## 승인 규칙

- `COMPOUND -> CYCLE_END`는 chief + 사용자 승인 필수
- 승인 누락 상태에서 자동 전환 금지
