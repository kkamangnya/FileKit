# FileKit

FileKit은 Windows에서 파일을 정리하고 압축하거나 이미지와 문서를 변환하는 데스크톱 앱입니다. Tauri 2와 Rust가 로컬 파일을 처리하고 React와 TypeScript로 만든 화면에서 작업을 관리합니다.

## 파일 정리

1. **파일 정리**에서 파일이나 폴더를 추가합니다. **다운로드**와 **바탕화면** 버튼으로 해당 폴더를 목록에 넣을 수도 있습니다.
2. 정리 방식과 출력 폴더를 선택합니다. 폴더를 선택했다면 바로 안의 파일만 처리합니다. **하위 폴더 포함**을 켜면 하위 폴더까지 검사합니다. 출력 폴더 자체는 검사에서 제외합니다.
3. **미리보기**에서 대상 폴더와 파일 수를 확인합니다. 미리보기는 파일을 만들거나 옮기지 않습니다.
4. **정리**를 누르면 기본적으로 파일을 복사합니다. **파일 복사**를 끄면 확인 후 이동합니다. 같은 이름의 파일이 있으면 기본적으로 번호를 붙입니다.

| 방식 | 분류 기준 | 폴더 예시 |
| --- | --- | --- |
| 확장자별 | 영문 소문자 확장자 | `jpg`, `pdf`, `no-extension` |
| 날짜별 | PC 현지 시간으로 변환한 최종 수정일 | `2026`, `2026-05`, `2026-05-23` |
| 크기별 | 직접 설정하는 경계값 3개 | `01_0-1MiB`, `02_1-10MiB`, `03_10-100MiB`, `04_100MiB+` |

크기별 정리의 기본 경계는 1, 10, 100MiB입니다. 경계값과 정확히 같은 크기는 다음 구간에 들어갑니다. 예를 들어 10MiB 파일은 10MiB 이상 100MiB 미만 폴더로 갑니다.

## 파일 선택과 중복 검사

- **Ctrl+O**로 파일을 추가합니다. 대시보드, 압축, 파일 정리에서는 **Ctrl+Shift+O**로 폴더도 추가할 수 있습니다.
- 선택 목록은 한 번에 30개씩 표시합니다. **Ctrl+F**로 전체 목록에서 파일명이나 경로를 검색할 수 있습니다. 검색이나 페이지 이동은 작업 대상에 영향을 주지 않습니다. 행의 **×**를 누르면 선택 목록에서만 빠집니다.
- 용량 합계는 크기를 확인한 파일만 더한 값입니다. 폴더 안의 파일은 포함하지 않습니다.

대시보드에서 **중복 파일 찾기**를 열고 파일이나 폴더를 선택한 다음 **중복 파일 찾기**를 누르세요. 출력 폴더는 필요 없습니다. 파일 크기가 같은 후보만 SHA-256으로 비교하며 원본을 수정하거나 삭제하지 않습니다. 같은 경로를 여러 번 선택해도 한 번만 검사합니다. 심볼릭 링크, 읽을 수 없는 항목, 검사 중 변경이 확인된 파일은 건너뛰고 개수를 표시합니다.

## 압축과 변환

- **압축**에서 ZIP, 7Z, TAR, GZ를 선택할 수 있습니다. GZ는 단일 파일을 `.gz`로, 여러 파일이나 폴더를 `.tar.gz`로 만듭니다. ZIP은 AES-256 암호와 MiB 단위 분할을 지원합니다. 분할 ZIP을 풀 때는 모든 조각을 같은 폴더에 두고 `.zip.001`을 선택하세요. 압축할 때 빈 폴더와 심볼릭 링크는 포함하지 않습니다.
- **이미지 도구**에서 PNG, JPG, WebP 변환과 크기 조절을 지원합니다. EXIF 제거를 끄면 지원하는 입력 형식의 EXIF를 출력에 복사합니다. WebP 품질을 100으로 설정하거나 EXIF를 보존하면 무손실로 저장합니다.
- **PDF 도구**에서 여러 PDF와 이미지를 선택 순서대로 합치거나 PDF 하나를 쪽별 또는 범위별로 나눌 수 있습니다. `1-3, 5`는 두 파일을 만듭니다. 용량 줄이기는 이미지 해상도를 유지하며 더 작아졌을 때만 사본을 저장합니다. 암호가 설정된 PDF는 지원하지 않습니다. 병합·분할 후에는 문서 수준의 책갈피, 양식, 전자서명이 유지되지 않습니다.
- **변환**에서 DOCX, PPTX, XLSX의 본문을 TXT로 추출하거나 CSV·TSV를 JSON으로 변환할 수 있습니다. JSON과 YAML 파일의 상호 변환도 지원합니다. Office 문서를 PDF로 변환하려면 Windows 기본 설치 경로에 LibreOffice가 있어야 합니다.
- **개발자 도구**는 CSV·TSV 미리보기, JSON 정렬과 압축, YAML 변환, Base64, SHA-256과 MD5 계산을 지원합니다. 미리보기는 UTF-8과 CP949를 지원하며 200행, 64열, 셀당 160자, 최대 4MiB로 제한합니다. CSV를 JSON으로 변환할 때는 전체 행을 읽고 앞자리 0 등을 보존하도록 값을 문자열로 저장합니다.
- **워크플로우**는 이미지 변환, PDF 생성, ZIP 압축, 파일 정리 단계를 순서대로 실행합니다. 각 단계는 앞 단계가 만든 파일을 사용합니다. 원본과 중간 결과는 보존합니다. 현재 단계 구성 한 개를 이 PC에 저장하고 불러올 수 있습니다. 입력 파일과 출력 폴더 경로는 저장하지 않습니다.

## 설치 방법

### 릴리스 빌드 설치

GitHub Actions의 Windows Tauri Build 워크플로우가 성공하면 artifact에서 Windows 설치 파일을 받을 수 있습니다.

- NSIS installer: `FileKit_0.2.0_x64-setup.exe`
- MSI installer: `FileKit_0.2.0_x64_en-US.msi`
- Portable executable: `filekit.exe`

### 로컬에서 실행

```powershell
npm ci
npm run tauri:dev
```

### 로컬에서 설치 파일 빌드

```powershell
npm ci
npm run tauri:build
```

빌드 결과물은 기본적으로 `src-tauri/target/release/bundle/` 아래에 생성됩니다.

## 개발 환경

- Windows 10/11
- Microsoft Edge WebView2 Runtime
- Node.js 20 이상 권장
- npm 10 이상 권장
- Rust stable, Rust 1.93 이상
- Visual Studio C++ 빌드 도구, Windows SDK, CMake

주요 명령어:

```powershell
npm run dev          # Vite 개발 서버
npm run tauri:dev    # Tauri 데스크톱 앱 개발 실행
npm run build        # TypeScript + Vite frontend build
npm run tauri:build  # Windows desktop bundle build
```

Rust backend만 확인하려면 다음 명령을 사용합니다.

```powershell
cd src-tauri
cargo check
cargo test
```

## 프로젝트 구조

```text
src/
  components/     공통 UI와 레이아웃
  features/       기능별 UI 모듈
  hooks/          Tauri 이벤트와 drag/drop hooks
  lib/            Tauri invoke wrapper, i18n, utilities
  pages/          사이드바 페이지 단위 화면
  stores/         React Context 기반 앱 상태
  types/          frontend 공유 타입

src-tauri/
  src/commands/     Tauri command entrypoints
  src/services/     progress, filesystem 등 공통 서비스
  src/file_ops/     파일 정리와 경로 처리
  src/converters/   이미지, Office 문서, CSV 처리
  src/compression/  ZIP, 7Z, TAR, GZ 및 분할 파일 처리
  src/pdf/          PDF 생성, 분할, 최적화
  src/hash/         SHA256/MD5 hash
  src/workflows/    단계 검증과 순차 실행
```

## 파일 처리 시 유의 사항

- 원본 보존이 기본값입니다. 이동과 덮어쓰기는 확인 후 실행합니다. 다른 드라이브로 이동할 수 없으면 복사를 사용하세요.
- 작업 취소나 오류가 발생하면 이미 저장되거나 이동된 파일은 그대로 남습니다. 다시 실행하기 전에 결과 폴더와 작업 로그를 확인하세요.
- ZIP 분할 작업에는 전체 압축 파일과 분할본을 동시에 저장할 수 있는 임시 공간이 필요합니다.

## GitHub Actions

`.github/workflows/windows-tauri-build.yml` 워크플로우는 Windows runner에서 다음을 자동 수행합니다.

- npm dependency 설치
- frontend build
- Rust check 및 테스트
- Tauri Windows bundle build
- MSI/NSIS/EXE artifact 업로드

## 로드맵

- 릴리스 서명 및 자동 업데이트
- 여러 워크플로우 구성 저장과 내보내기
- PDF 책갈피와 양식 보존 개선

## 라이선스

TBD
