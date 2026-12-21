# TV 安卓版构建脚本（不依赖 gradle：aapt2 + javac + d8 + zipalign + apksigner）
$ErrorActionPreference = 'Stop'
$env:JAVA_HOME = 'C:\Users\TAN\android-tools\jdk-17.0.21.1+2'
$sdk    = 'C:\Users\TAN\android-tools\sdk'
$bt     = Join-Path $sdk 'build-tools\34.0.0'
$androidJar = Join-Path $sdk 'platforms\android-34\android.jar'
$proj   = 'C:\Users\TAN\Doubao\chats\2026-12-17\new-chat\TVAndroid'
$out    = Join-Path $proj 'build'
$java   = Join-Path $env:JAVA_HOME 'bin\javac.exe'
$javaExe= Join-Path $env:JAVA_HOME 'bin\java.exe'
$keytool= Join-Path $env:JAVA_HOME 'bin\keytool.exe'
$ks     = Join-Path $proj 'tv-release.jks'

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Path $out | Out-Null

Write-Output '[1/7] 编译资源'
& (Join-Path $bt 'aapt2.exe') compile --dir (Join-Path $proj 'res') -o (Join-Path $out 'res.zip')
if ($LASTEXITCODE -ne 0) { throw 'aapt2 compile 失败' }

Write-Output '[2/7] 链接资源与清单'
& (Join-Path $bt 'aapt2.exe') link -o (Join-Path $out 'base.apk') -I $androidJar `
    --manifest (Join-Path $proj 'AndroidManifest.xml') `
    -R (Join-Path $out 'res.zip') `
    --java (Join-Path $out 'gen') `
    --min-sdk-version 24 --target-sdk-version 34 `
    --version-code 1 --version-name 1.0.0 `
    -A (Join-Path $proj 'assets') --auto-add-overlay
if ($LASTEXITCODE -ne 0) { throw 'aapt2 link 失败' }

Write-Output '[3/7] 编译 Java'
$srcs = Get-ChildItem (Join-Path $proj 'src') -Recurse -Filter *.java | ForEach-Object { $_.FullName }
New-Item -ItemType Directory -Path (Join-Path $out 'classes') | Out-Null
& $java -encoding UTF-8 -nowarn -source 8 -target 8 -bootclasspath $androidJar `
    -d (Join-Path $out 'classes') @srcs 2>&1 | Where-Object { $_ -notmatch 'bootstrap class path|源值 8|目标值 8|warning' }
if ($LASTEXITCODE -ne 0) { throw 'javac 失败' }

Write-Output '[4/7] dex（d8）'
$classes = Get-ChildItem (Join-Path $out 'classes') -Recurse -Filter *.class | ForEach-Object { $_.FullName }
New-Item -ItemType Directory -Path (Join-Path $out 'dex') | Out-Null
& $javaExe -cp (Join-Path $bt 'lib\d8.jar') com.android.tools.r8.D8 --lib $androidJar --min-api 24 --release --output (Join-Path $out 'dex') @classes
if ($LASTEXITCODE -ne 0) { throw 'd8 失败' }

Write-Output '[5/7] 打包 dex 进 apk'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open((Join-Path $out 'base.apk'), 'Update')
# aapt2 在 Windows 上会把 assets 的子目录写成反斜杠，Android 端按 web/init.js 找不到，这里统一改成正斜杠
$bad = @($zip.Entries | Where-Object { $_.FullName -like '*\*' })
foreach ($e in $bad) {
    $fixed = $e.FullName.Replace('\', '/')
    $ms = New-Object System.IO.MemoryStream
    $s = $e.Open(); $s.CopyTo($ms); $s.Dispose()
    $ms.Position = 0
    $ne = $zip.CreateEntry($fixed, [System.IO.Compression.CompressionLevel]::Optimal)
    $os = $ne.Open(); $ms.CopyTo($os); $os.Dispose(); $ms.Dispose()
    $e.Delete()
}
$dexPath = Join-Path $out 'dex\classes.dex'
[void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $dexPath, 'classes.dex', 'Optimal')
$zip.Dispose()

Write-Output '[6/7] 对齐'
& (Join-Path $bt 'zipalign.exe') -f 4 (Join-Path $out 'base.apk') (Join-Path $out 'aligned.apk')
if ($LASTEXITCODE -ne 0) { throw 'zipalign 失败' }

Write-Output '[7/7] 签名'
if (-not (Test-Path $ks)) {
    & $keytool -genkeypair -keystore $ks -alias tv -keyalg RSA -keysize 2048 -validity 10000 `
        -storepass tv123456 -keypass tv123456 -dname "CN=TV, OU=TV, O=TV, L=Chongqing, S=Chongqing, C=CN" 2>&1 | Out-Null
}
$final = Join-Path $out 'TV-android.apk'
& (Join-Path $bt 'apksigner.bat') sign --ks $ks --ks-pass pass:tv123456 --key-pass pass:tv123456 `
    --out $final (Join-Path $out 'aligned.apk')
if ($LASTEXITCODE -ne 0) { throw 'apksigner 失败' }
& (Join-Path $bt 'apksigner.bat') verify $final 2>&1 | Select-Object -First 3

$fi = Get-Item $final
Write-Output ("OK  " + $fi.FullName + "  " + $fi.Length + " B")
