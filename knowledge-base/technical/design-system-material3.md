---
domain: technical
audience: [chief, lead, member]
keywords: [design,system,material3]
last-updated: 2026-03-01
---
# Design System Material3

## 목적

- `designsystem` 패키지를 단일 디자인 토큰 SoT로 사용한다.
- 메뉴 기반 색상 팔레트를 Material Design 3 역할 체계로 표준화한다.
- 웹/모바일/기타 언어에서 동일한 의미의 토큰을 일관되게 사용한다.

## 단일 기준 (SoT)

- 소스 토큰: `designsystem/tokens/material3.tokens.json`
- 생성 산출물(`designsystem/dist/*`)은 빌드 결과물이며 직접 수정 금지

## 비타협 규칙 (Mandatory)

- 하드코딩 색상값(`#[0-9a-fA-F]{6}` 또는 임의 `rgba`)을 새 UI 코드에 직접 추가하지 않는다.
- 색/타이포/shape 변경은 먼저 토큰 소스에 반영하고 산출물을 재생성한다.
- 플랫폼별 임의 네이밍으로 색상을 재정의하지 않는다. `sys.color.*` 역할명을 우선 사용한다.
- 신규 컴포넌트 색상은 `component.*` 토큰으로 추가하고, 화면 코드에는 토큰 변수만 사용한다.

## 토큰 네이밍 규칙

- 글로벌 역할: `sys.color.<role>` (M3)
- 컴포넌트 역할: `component.<area>.<element>.<state>`
- 참조 팔레트: `ref.color.*`
- snake/camel 혼용 금지, 계층은 dot path 사용

## 플랫폼 매핑 규칙

- Web:
  - `dist/web/material3.css`의 `--md-sys-color-*`, `--ac-*` 변수 사용
- Android:
  - `dist/android/material3_tokens.xml`의 `md_sys_color_*`, `ac_*` 리소스 사용
- iOS:
  - `dist/ios/material3_tokens.json`을 Swift Theme로 로드
- 기타 언어:
  - `dist/portable/material3.tokens.json` 키-값 맵을 기준으로 자체 어댑터 구현

## 변경 절차

1. `designsystem/tokens/material3.tokens.json` 수정
2. `node designsystem/scripts/build.mjs` 실행
3. 소비 앱(web/mobile)에서 변수/리소스 참조 업데이트
4. 타입체크/빌드 검증

## 검증 체크리스트

- 메뉴/네비게이션 관련 새 스타일에 하드코딩 색상 없음
- 변경된 토큰이 `dist/web`, `dist/android`, `dist/ios`, `dist/portable`에 반영됨
- 접근성 대비가 필요한 텍스트는 `on*` 역할 토큰 사용
- PR 설명에 변경된 토큰 키 목록 포함
