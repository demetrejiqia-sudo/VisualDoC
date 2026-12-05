# VisualDoC

Плавающий док с виджетами для Windows 10/11 (x64), заменяющий панель задач.

![Док VisualDoC](docs/visualdoc-dock.png)

Закреплённые и открытые программы, поиск, музыка, календарь, погода, системные показатели, громкость и часы в одной панели.

## Возможности

- **Своё автообновление.** Обновления берутся из своей папки (локальной или сетевой), и установщик запускается только если подписан ключом VisualDoC.
- **Мало памяти.** Языки интерфейса загружаются по требованию, все окна используют один процесс отрисовки WebView2, скрытый док освобождает память.
- **Spotify** в виджете музыки, язык ввода на доке, стекло в стиле macOS.

## Сборка

Нужны: Node.js, Rust (rustup) и Visual Studio Build Tools (C++).

```powershell
npm ci
npm run tauri build
```

Установщик появится в `src-tauri\target\release\bundle\nsis\`.

## Выпуск обновления

```powershell
powershell -ExecutionPolicy Bypass -File scripts\publish-update.ps1 -Version 2.1.4
```

Скрипт обновит номер версии, соберёт, подпишет приватным ключом (`%USERPROFILE%\.visualdoc-keys\visualdoc-update.key`, в репозиторий не попадает) и выложит в папку обновлений. На других компьютерах путь к сетевой папке указывается в `%APPDATA%\visualdoc\update-source.txt`.

Если панель задач Windows пропала, **Ctrl + Alt + Shift + R** возвращает её.

## Лицензия

MIT, см. [LICENSE](LICENSE).
