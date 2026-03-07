# Design Token Guide

## 토큰 구조

- DTCG 스타일 JSON을 사용한다.
- 토큰 노드는 `$value`를 가져야 하며, 가능하면 `$type`을 함께 명시한다.
- 현재 주요 네임스페이스는 `sys.color`, `sys.typescale`, `sys.shape`, `sys.elevation`, `component.*`다.

## 네이밍 규칙

| 영역 | 규칙 | 예시 |
|---|---|---|
| 시스템 색상 | `sys.color.*` | `sys.color.primary` |
| 시스템 타입스케일 | `sys.typescale.*` | `sys.typescale.body-large` |
| 컴포넌트 토큰 | `component.<feature>.*` | `component.menu.panel.container` |

## 값 규칙

- 색상은 `#RRGGBB`, `#RRGGBBAA`, `rgb()`, `rgba()` 포맷을 사용한다.
- 새 토큰을 추가할 때는 재사용 가능한 시스템 토큰인지, 특정 컴포넌트 토큰인지 먼저 구분한다.
- 제품별 임시 상수는 금지하고, 필요한 경우 토큰으로 승격한다.
