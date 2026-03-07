# Designsystem Build Guide

## build.mjs 역할

`scripts/build.mjs`는 토큰 SoT를 읽어 웹, Android, iOS, portable 산출물로 변환한다.

## 현재 출력

| 출력 | 파일 | 비고 |
|---|---|---|
| Web | `dist/web/material3.css` | CSS 변수와 alias |
| Android | `dist/android/material3_tokens.xml` | `color` 리소스 |
| iOS | `dist/ios/material3_tokens.json` | RGBA 포함 JSON |
| Portable | `dist/portable/material3.tokens.json` | 평탄화 토큰 맵 |

## 수정 규칙

- 새 플랫폼 출력을 추가하면 `mkdir`/`writeFile` 단계와 문서를 같이 갱신한다.
- CSS 변수명, Android 리소스명, iOS JSON 키는 결정론적으로 생성되어야 한다.
- `dist/**`는 generated output이므로 직접 수정하지 않는다.
