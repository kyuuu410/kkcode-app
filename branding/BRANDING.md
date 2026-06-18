# KKcode 브랜딩

마스코트는 KKcode의 상징이다 — 모든 셸/앱에 일관되게 사용한다.

## 자산

| 파일 | 용도 |
|------|------|
| `kkcode-mascot.ico` | Windows 실행파일 / Electron 앱 아이콘 / 바탕화면 바로가기 |
| `kkcode-mascot.png` (256) | 캐논 원본 (about 화면, 스토어, 큰 표시) |
| `kkcode-mascot-256/128/64/48/32/16.png` | 크기별 — UI·트레이·아이콘 세트 |
| `favicon-32.png` | 브라우저 탭 파비콘 (Theia 브라우저 앱) |

원본 256px는 .ico 안의 native PNG 프레임을 그대로 추출한 것.

## 새 Theia 앱(`kkcode-app`)에 연결할 지점 (Stage 1 때 적용)

- **파비콘**: 브라우저 탭에 `favicon-32.png` → 탭에 마스코트
- **창/앱 아이콘**: Electron 패키징 시 `kkcode-mascot.ico`
- **Agent Console 헤더**: 콘솔 상단 로고로 256/64 PNG
- **about / welcome**: 256 PNG

> 앱 이름은 이미 `KKcode`로 설정됨(package.json applicationName). 아이콘만 위처럼 연결하면 마스코트가 새 앱 전체에 그대로 이어진다.
