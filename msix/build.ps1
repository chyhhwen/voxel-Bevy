<#
把遊戲包成 MSIX,上架 Microsoft Store 用。做法跟毛球貓(Yarncat)一樣,說明見同一個資料夾的 README.md。

產出放在 -OutDir(預設 target\msix):
  VOXEL_<版本>_x64.msix  上傳到 Partner Center 的套件。沒有簽章,商店審核通過後會幫忙簽
  test\                  同一份內容不壓縮,開「開發人員模式」就能在自己電腦上裝起來測

要用到 Rust 和 Windows SDK 的 makeappx.exe、makepri.exe。
#>
param(
    # 編好的 exe;不給就先編一份正式版
    [string]$Exe,
    # 產出放哪
    [string]$OutDir,
    # 四段的版本號;不給就拿 Cargo.toml 的版本,後面補一個 .0
    [string]$Version,
    # makeappx.exe、makepri.exe 所在的資料夾;不給就到 Windows SDK 裡找
    [string]$SdkBin
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

if ($env:GITHUB_ACTIONS -eq 'true') {
    # 不然 GitHub Actions 紀錄裡的中文會變問號。不能有 BOM:第一行是 ::warning:: 時會認不出來
    try { [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false } catch { }
}

# 還不能送審、但可以先在自己電腦測的情況,只警告不中斷。
# 在 GitHub Actions 上會變成黃色的警告,那次執行的頁面最上面就看得到
function Warn([string]$Message) {
    if ($env:GITHUB_ACTIONS -eq 'true') { Write-Host "::warning::$Message" } else { Write-Warning $Message }
}

$repo = Split-Path -Parent $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $repo 'target\msix' }
# .NET 的函式不認得 PowerShell 的目前資料夾,相對路徑先換成完整路徑
$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)

function Find-SdkTool([string]$Name) {
    if ($SdkBin) {
        $path = Join-Path $SdkBin $Name
        if (Test-Path $path) { return $path }
        throw "$SdkBin 裡沒有 $Name"
    }
    # Windows SDK 可能裝了好幾版,挑最新的
    $found = Get-ChildItem (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin') -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^\d+(\.\d+){3}$' } |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$Name" } |
        Where-Object { Test-Path $_ } |
        Select-Object -First 1
    if (-not $found) { throw "找不到 ${Name}:要裝 Windows SDK,或用 -SdkBin 指定它所在的資料夾" }
    return $found
}

# 先找好工具、檢查好版本號,有問題就不用白編一次
$makepri = Find-SdkTool 'makepri.exe'
$makeappx = Find-SdkTool 'makeappx.exe'

# ---- 版本號 ----

if (-not $Version) {
    $toml = [IO.File]::ReadAllText((Join-Path $repo 'Cargo.toml'), [Text.Encoding]::UTF8)
    if ($toml -notmatch '(?ms)^\[package\].*?^version\s*=\s*"(\d+\.\d+\.\d+)"') { throw 'Cargo.toml 的 [package] 裡找不到 x.y.z 的版本號' }
    $Version = "$($Matches[1]).0"
}
if ($Version -notmatch '^\d{1,5}(\.\d{1,5}){3}$') { throw "MSIX 的版本號要是四段數字:$Version" }
$v = @($Version.Split('.') | ForEach-Object { [int]$_ })
if (@($v | Where-Object { $_ -gt 65535 }).Count) { throw "MSIX 版本號每一段最大 65535:$Version" }
if ($v[0] -eq 0) { Warn "版本號 $Version 的第一段是 0,商店不收。送審前把 Cargo.toml 的版本升到 1.0.0 以上" }
if ($v[3] -ne 0) { Warn "版本號 $Version 的第四段不是 0,商店不收(第四段留給商店用)" }

# ---- 編正式版 ----

if (-not $Exe) {
    # +crt-static 把 C 執行階段編進 exe:不是每台電腦都有 VCRUNTIME140.dll,沒有就開不起來。
    # 指定 --target 會編到自己的資料夾,平常 cargo build 編好的東西不會因為這個設定重編
    $target = 'x86_64-pc-windows-msvc'
    Push-Location $repo
    try {
        & cargo build --release --target $target --config "target.$target.rustflags=['-C','target-feature=+crt-static']"
        if ($LASTEXITCODE -ne 0) { throw "cargo build 失敗(結束代碼 $LASTEXITCODE)" }
    } finally { Pop-Location }
    $Exe = Join-Path $repo "target\$target\release\voxel-desktop.exe"
}
if (-not (Test-Path $Exe -PathType Leaf)) { throw "找不到 $Exe" }
$Exe = (Resolve-Path $Exe).Path

# ---- AppxManifest.xml ----

$manifest = New-Object Xml.XmlDocument
$manifest.PreserveWhitespace = $true
$manifest.Load((Join-Path $PSScriptRoot 'AppxManifest.xml'))
$ns = New-Object Xml.XmlNamespaceManager $manifest.NameTable
$ns.AddNamespace('m', 'http://schemas.microsoft.com/appx/manifest/foundation/windows10')
$identity = $manifest.SelectSingleNode('/m:Package/m:Identity', $ns)
if ($identity.GetAttribute('Name') -match 'FILL-IN') {
    Warn 'AppxManifest.xml 的 Name 還沒填 Partner Center 給的值。這個 .msix 可以在自己電腦測,但還不能送審'
}
$identity.SetAttribute('Version', $Version)
$exeName = (Get-Item $Exe).Name
$manifest.SelectSingleNode('/m:Package/m:Applications/m:Application', $ns).SetAttribute('Executable', $exeName)

# ---- 排好要包進去的檔案 ----

New-Item -ItemType Directory -Force $OutDir | Out-Null
$layout = Join-Path $OutDir 'test'
$logo = Join-Path $layout 'logo'
$msix = Join-Path $OutDir "VOXEL_$($Version)_x64.msix"
# 只清掉這支腳本上次產出的東西,-OutDir 指到別的資料夾也不會誤刪
if (Test-Path $layout) {
    if (-not (Test-Path (Join-Path $layout 'AppxManifest.xml'))) { throw "$layout 不是這支腳本產出的,先移走或換一個 -OutDir" }
    # 先刪 exe:測試版還開著就停在這裡,其他檔案都還在,關掉遊戲再跑一次就好
    Remove-Item (Join-Path $layout '*.exe')
    Remove-Item $layout -Recurse -Force
}
Get-ChildItem $OutDir -Filter 'VOXEL_*_x64.msix' | Remove-Item
New-Item -ItemType Directory $logo, (Join-Path $layout 'assets') | Out-Null
Copy-Item $Exe (Join-Path $layout $exeName)
# 開起來才讀的只有字型和著色器;圖和鋼琴錄音已經編進 exe
foreach ($d in 'fonts', 'shaders') { Copy-Item (Join-Path $repo "assets\$d") (Join-Path $layout 'assets') -Recurse }
$manifest.Save((Join-Path $layout 'AppxManifest.xml'))

# ---- 圖示 ----

Add-Type -AssemblyName System.Drawing

$src = New-Object System.Drawing.Bitmap (Join-Path $PSScriptRoot 'icon.png')
if ($src.Width -ne $src.Height -or $src.Width -lt 400) { throw 'icon.png 要是邊長 400 以上的正方形' }

# 畫一張 Size×Size 的透明圖:圖示縮到邊長的 Fill 比例,放在正中間
function Save-Logo([string]$Name, [int]$Size, [double]$Fill) {
    $px = [int][Math]::Round($Size * $Fill)
    $at = [int][Math]::Floor(($Size - $px) / 2)
    $bmp = New-Object System.Drawing.Bitmap $Size, $Size, ([System.Drawing.Imaging.PixelFormat]::Format32bppPArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $edge = New-Object System.Drawing.Imaging.ImageAttributes
    try {
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
        # 沒有這行,縮小時最外圈會混到圖外面的透明,邊緣變淡
        $edge.SetWrapMode([System.Drawing.Drawing2D.WrapMode]::TileFlipXY)
        $to = New-Object System.Drawing.Rectangle $at, $at, $px, $px
        $g.DrawImage($src, $to, 0, 0, $src.Width, $src.Height, [System.Drawing.GraphicsUnit]::Pixel, $edge)
        $bmp.Save((Join-Path $logo $Name), [System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $edge.Dispose(); $g.Dispose(); $bmp.Dispose() }
}

# 照縮放比例換算邊長,.5 一律進位(150 的 125% 是 188);[Math]::Round 預設是銀行家捨入,會變成 62
function Scale([int]$Size, [int]$Percent) {
    [int][Math]::Round($Size * $Percent / 100, [MidpointRounding]::AwayFromZero)
}

# 檔名裡的 scale-200、targetsize-24 讓 Windows 照螢幕縮放比例挑尺寸(下面的 makepri 會建索引)
foreach ($scale in 100, 125, 150, 200, 400) {
    # 開始功能表、搜尋、設定裡的 app 清單
    Save-Logo "Square44x44Logo.scale-$scale.png" (Scale 44 $scale) 1
    # Windows 10 開始功能表的磚,下面會壓著遊戲名稱,所以圖案小一點
    Save-Logo "Square150x150Logo.scale-$scale.png" (Scale 150 $scale) 0.66
    # 安裝畫面
    Save-Logo "StoreLogo.scale-$scale.png" (Scale 50 $scale) 1
}
foreach ($size in 16, 24, 32, 48, 256) {
    Save-Logo "Square44x44Logo.targetsize-$size.png" $size 1
    # 不墊底色的版本,開始功能表、工作列優先用
    Save-Logo "Square44x44Logo.targetsize-$($size)_altform-unplated.png" $size 1
}
$src.Dispose()

# ---- 打包 ----

# 這兩個工具很囉唆,成功時不印,失敗才把輸出印出來
function Invoke-Tool([string]$Tool, [string[]]$Arguments) {
    $log = & $Tool @Arguments
    if ($LASTEXITCODE -ne 0) {
        $log | Write-Host
        throw "$(Split-Path -Leaf $Tool) 失敗(結束代碼 $LASTEXITCODE)"
    }
}

# resources.pri:圖示的索引,Windows 靠它找到 scale-200 這些不同尺寸的檔案。
# 設定檔放在暫存資料夾,不然會被當成資源一起包進去
$work = Join-Path ([IO.Path]::GetTempPath()) "voxel-msix-$([guid]::NewGuid())"
New-Item -ItemType Directory $work | Out-Null
try {
    $priConfig = Join-Path $work 'priconfig.xml'
    Invoke-Tool $makepri @('createconfig', '/cf', $priConfig, '/dq', 'zh-TW', '/pv', '10.0.0', '/o')
    # 預設會把 scale-200 這些圖示拆到另外的 resources.scale-200.pri,那是給商店分開下載的資源套件用的。
    # 只包一個 .msix 時 Windows 只讀 resources.pri,拆出去的就找不到,高解析度螢幕會拿 100% 的圖硬放大
    $config = New-Object Xml.XmlDocument
    $config.Load($priConfig)
    $packaging = $config.SelectSingleNode('/resources/packaging')
    if ($packaging) { [void]$config.DocumentElement.RemoveChild($packaging) }
    $config.Save($priConfig)
    Invoke-Tool $makepri @('new', '/pr', $layout, '/cf', $priConfig, '/mn', (Join-Path $layout 'AppxManifest.xml'), '/of', (Join-Path $layout 'resources.pri'), '/o')
} finally { Remove-Item $work -Recurse -Force }

Invoke-Tool $makeappx @('pack', '/d', $layout, '/p', $msix, '/o')

Write-Host "送審用:$msix"
Write-Host "測試用:$layout"
