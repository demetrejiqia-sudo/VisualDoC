# Собирает новую версию VisualDoC, подписывает её вашим ключом и выкладывает в папку обновлений.
# Пример:  powershell -ExecutionPolicy Bypass -File scripts\publish-update.ps1 -Version 2.1.4 -Target "F:\Work\Programs\VisualDoC\Updates"
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Target = "F:\Work\Programs\VisualDoC\Updates",
    [string]$Notes = "",
    [string]$Key = "$env:USERPROFILE\.visualdoc-keys\visualdoc-update.key"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Версия должна быть вида 2.1.4" }
if (-not (Test-Path $Key)) { throw "Не найден приватный ключ: $Key" }
if (-not (Test-Path $Target)) { New-Item -ItemType Directory -Force $Target | Out-Null }

# 1. Номер версии во всех трёх местах
$utf8 = New-Object System.Text.UTF8Encoding($false)
foreach ($f in "package.json", "src-tauri\tauri.conf.json") {
    $t = [IO.File]::ReadAllText("$root\$f") -replace '"version":\s*"[^"]+"', "`"version`": `"$Version`""
    [IO.File]::WriteAllText("$root\$f", $t, $utf8)
}
$cargo = [IO.File]::ReadAllText("$root\src-tauri\Cargo.toml")
$cargo = [regex]::new('(?m)^version = "[^"]+"').Replace($cargo, "version = `"$Version`"", 1)
[IO.File]::WriteAllText("$root\src-tauri\Cargo.toml", $cargo, $utf8)

# 2. Сборка (папка обновлений вшивается в программу)
$env:VISUALDOC_UPDATE_SOURCE = $Target
npm run tauri build
if ($LASTEXITCODE -ne 0) { throw "Сборка не удалась" }

# 3. Подпись своим ключом
$name = "VisualDoC_${Version}_x64-setup.exe"
$exe = "$root\src-tauri\target\release\bundle\nsis\$name"
if (-not (Test-Path $exe)) { throw "Не найден установщик: $exe" }
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
npx tauri signer sign -f $Key $exe
if ($LASTEXITCODE -ne 0) { throw "Подпись не удалась" }

# 4. Выкладка: сначала файлы, latest.json последним, чтобы программы не увидели неполную версию
Copy-Item $exe, "$exe.sig" $Target -Force
$manifest = @{ version = $Version; file = $name; notes = $Notes; date = (Get-Date).ToString("o") } | ConvertTo-Json
[IO.File]::WriteAllText("$Target\latest.json", $manifest, $utf8)
Write-Host "Готово: версия $Version выложена в $Target" -ForegroundColor Green
