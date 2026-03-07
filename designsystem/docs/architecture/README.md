# Designsystem Architecture

## 개요

`designsystem`은 하나의 토큰 소스에서 여러 플랫폼 산출물을 만드는 빌드 전용 패키지다.

## 디렉터리 구조

| 경로 | 역할 |
|---|---|
| `tokens/material3.tokens.json` | 단일 SoT 토큰 |
| `schemas/design-tokens.schema.json` | 토큰 구조 검증 스키마 |
| `scripts/build.mjs` | 플랫폼 변환기 |
| `dist/web/material3.css` | CSS 변수 |
| `dist/android/material3_tokens.xml` | Android 색상 리소스 |
| `dist/ios/material3_tokens.json` | iOS/Swift 소비용 JSON |
| `dist/portable/material3.tokens.json` | 언어 독립 플랫 토큰 |

## 빌드 흐름

1. 토큰 JSON을 읽는다.
2. `$value` 노드를 순회해 평탄화된 엔트리 목록을 만든다.
3. 플랫폼별 변수명/리소스명으로 변환한다.
4. `dist/` 하위에 산출물을 기록한다.

## 변경 원칙

- 수동 편집 대상은 `tokens/`와 `schemas/`, `scripts/build.mjs`뿐이다.
- 산출물 추가 시 입력 토큰 구조를 먼저 변경하지 말고 출력 명세부터 정한다.
