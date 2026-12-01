@echo off
chcp 65001 >nul
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 goto norust

echo Собираю exe. Первый раз это займёт 5-10 минут, дальше - секунды...
cargo build --release
if errorlevel 1 goto failed

copy /y "target\release\qyzyljar-library.exe" "..\QYZYLJAR Library.exe" >nul
if errorlevel 1 goto copyfail

echo.
echo Готово! Файл "QYZYLJAR Library.exe" лежит в папке с книгами, рядом с папкой QYZYLJAR_LIBRARY.
echo Запускайте его двойным щелчком.
pause
exit /b 0

:norust
echo Rust не найден. Установите его с https://rustup.rs, перезапустите компьютер и откройте этот файл снова.
pause
exit /b 1

:failed
echo.
echo Сборка не удалась. Скопируйте текст ошибки выше и пришлите его.
pause
exit /b 1

:copyfail
echo Не удалось скопировать exe. Если программа сейчас открыта - закройте её и запустите этот файл снова.
pause
exit /b 1
