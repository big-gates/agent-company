# @agent-company/designsystem

플랫폼 독립(Material Design 3 기반) 디자인 토큰 패키지다.

## 목표

- 메뉴(햄버거/사이드바)에서 검증된 색상을 기준으로 M3 역할(`sys.color`)을 정의한다.
- 토큰 소스는 하나(`tokens/material3.tokens.json`)만 유지한다.
- Web, Android, iOS, 기타 언어에서 같은 토큰을 재사용한다.

## 구조

- `tokens/material3.tokens.json`: 단일 SoT 토큰(DTCG 스타일)
- `schemas/design-tokens.schema.json`: 토큰 파일 검증 스키마
- `scripts/build.mjs`: 플랫폼 산출물 생성기
- `dist/web/material3.css`: 웹 CSS 변수
- `dist/android/material3_tokens.xml`: Android `color` 리소스
- `dist/ios/material3_tokens.json`: iOS/Swift 변환용 JSON
- `dist/portable/material3.tokens.json`: 언어 독립 플랫 토큰

## 빌드

```bash
node designsystem/scripts/build.mjs
```

## 웹 사용

1. `web/src/app/main.tsx`에서 CSS 산출물 import
2. `globals.css`에서 하드코딩 대신 토큰 변수 사용

예시:

```css
background: var(--ac-component-menu-panel-container);
color: var(--md-sys-color-on-surface);
```

## Android 사용

- `designsystem/dist/android/material3_tokens.xml`을 `res/values/colors.xml`로 병합
- Compose MaterialTheme에서 `md_sys_color_*` 리소스 매핑

## iOS 사용

- `designsystem/dist/ios/material3_tokens.json`을 로드해 `Color` 확장 또는 Theme 객체 생성
- `tokens["sys.color.primary"].rgba` 값을 SwiftUI `Color(red:green:blue:opacity:)`로 매핑

## 기타 언어 사용

- `designsystem/dist/portable/material3.tokens.json`의 `tokens` 맵 사용
- 키 네이밍 규칙: `sys.color.*`, `component.menu.*`

## 변경 규칙

- 토큰 변경은 반드시 `tokens/material3.tokens.json`에서만 수행한다.
- 변경 후 `node designsystem/scripts/build.mjs`를 실행해 `dist/`를 갱신한다.
- 제품별 임시 색상 추가는 금지한다. 필요한 경우 토큰에 먼저 반영한다.
