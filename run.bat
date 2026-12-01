@echo off
chcp 65001 >nul
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust не найден. Установите его с https://rustup.rs и Visual Studio Build Tools, затем запустите снова.
  pause
  exit /b 1
)
cargo run --release
if errorlevel 1 pause
