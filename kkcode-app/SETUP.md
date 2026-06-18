# kkcode-app — 빌드 / 실행

Theia 1.72.3 기반 브라우저 앱. `theia-spike`에서 검증된 구성.

## 사전 요구

- Node 22.x (검증: 22.22.1)
- npm 10.x
- Python 3.x (node-gyp 네이티브 빌드용) — PATH에 없으면 `PYTHON` 환경변수로 지정
- Visual Studio Build Tools — **Desktop development with C++** 워크로드
- ⭐ **MSVC Spectre-mitigated libraries** (VS Installer → Individual components → "MSVC ... Spectre-mitigated libs")

## 설치 & 실행

```bash
# node-gyp가 진짜 파이썬을 쓰도록 (예시 경로)
set PYTHON=C:\Users\<you>\AppData\Local\Programs\Python\Python314\python.exe

npm install
npm run build      # theia build --mode development
npm run start      # http://127.0.0.1:3000
```

## ⚠️ Spectre 라이브러리 미설치 시 (스파이크 우회책)

Spectre-mitigated libs가 없으면 `@vscode/windows-ca-certs`(프록시 CA 인증서용 네이티브 모듈) 컴파일이
`MSB8040`로 실패하고 빌드가 깨진다. 스파이크에선 두 가지로 우회했다:

1. **windows-ca-certs 스텁** — `patches/vscode-windows-ca-certs/`의 두 파일을
   `node_modules/@vscode/windows-ca-certs/`에 덮어쓴다 (네이티브 대신 빈 배열 반환).
2. **esbuild 플러그인 패치** — `node_modules/@theia/bundle-plugin/lib/esbuild-plugin.js`의
   `@vscode/windows-ca-certs` onResolve 핸들러를 항상 `{ external: true }` 반환하도록 수정.

> 이 두 패치는 `node_modules` 안이라 `npm install` 시 사라진다.
> **권장: Spectre 라이브러리를 설치하면 패치가 전혀 필요 없다.**
> 패치 방식을 유지하려면 `patch-package` 도입을 검토할 것.

## 검증된 동작 (스파이크 기준)

- 부품 조립 + 커스텀 브랜딩(앱 이름 "KKcode")
- Monaco 에디터 · 파일탐색기 · 터미널 · 검색 · 디버그
- 마크다운/HTML 미리보기 (`@theia/preview`)
- 인-IDE 웹브라우저 (`@theia/mini-browser`)
- 확장 설치 패널 / open-vsx (`@theia/vsx-registry`)
- VS Code 확장 호스트 (`@theia/plugin-ext-vscode`) → LSP/디버깅 경로
