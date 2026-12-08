# Makes the made-up repositories the git plugin shows in the promotional video (tools/promo.ps1,
# the sixth cut): four repositories of a shop under DIR, each with its own state, and their upstreams
# as bare repositories in DIR-upstreams beside it (not under it: the plugin looks for repositories there). Every commit is by "demo" <demo@example.com>; no path of this
# machine is in any of them (DIR is on the demo drive).
#
#   pwsh tools/promo/git-world.ps1 -Dir U:\src
#
#   shop-api  files changed (one staged), two commits not pushed
#   web       one commit behind its upstream, a stash
#   docs      clean, up to date
#   billing   a merge with a conflict in progress
param([Parameter(Mandatory)][string]$Dir)
$ErrorActionPreference = 'Stop'

$upstreams = "$($Dir.TrimEnd('\', '/'))-upstreams"
New-Item -ItemType Directory -Force $Dir, $upstreams | Out-Null
$who = @('-c', 'user.name=demo', '-c', 'user.email=demo@example.com', '-c', 'init.defaultBranch=main', '-c', 'core.autocrlf=false')

function Invoke-Git([string]$repo, [string[]]$arguments) {
    & git @who -C $repo @arguments 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "git-world: git $($arguments -join ' ') in $repo failed" }
}
function Set-File([string]$repo, [string]$name, [string]$text) {
    $path = Join-Path $repo $name
    New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
    [IO.File]::WriteAllText($path, $text.Replace("`r`n", "`n"))
}
# A repository with its upstream: the commits given (a name and its files each), pushed.
function New-Repo([string]$name, [object[]]$commits) {
    $bare = Join-Path $upstreams "$name.git"
    & git @who init -q --bare $bare 2>&1 | Out-Null
    $repo = Join-Path $Dir $name
    & git @who init -q $repo 2>&1 | Out-Null
    foreach ($commit in $commits) {
        foreach ($file in $commit.files.Keys) { Set-File $repo $file $commit.files[$file] }
        Invoke-Git $repo @('add', '-A')
        Invoke-Git $repo @('commit', '-q', '-m', $commit.message)
    }
    Invoke-Git $repo @('remote', 'add', 'origin', $bare)
    Invoke-Git $repo @('push', '-q', '-u', 'origin', 'main')
    $repo
}

# shop-api: two commits not pushed, then work in progress (one file staged, one not, one new).
$api = New-Repo 'shop-api' @(
    @{ message = 'Start the API'; files = @{ 'README.md' = "# shop-api`n`nThe shop's HTTP API.`n"; 'src/main.rs' = "fn main() {`n    println!(`"listening on :8080`");`n}`n" } },
    @{ message = 'Add the cart routes'; files = @{ 'src/cart.rs' = "pub fn add(item: u32) -> u32 {`n    item`n}`n" } }
)
Set-File $api 'src/cart.rs' "pub fn add(item: u32, count: u32) -> u32 {`n    item * count`n}`n"
Invoke-Git $api @('commit', '-q', '-am', 'Count items in the cart')
Set-File $api 'src/orders.rs' "pub fn total(prices: &[u32]) -> u32 {`n    prices.iter().sum()`n}`n"
Invoke-Git $api @('add', 'src/orders.rs')
Invoke-Git $api @('commit', '-q', '-m', 'Add order totals')
Set-File $api 'src/main.rs' "fn main() {`n    let port = 8080;`n    println!(`"listening on :{port}`");`n}`n"
Invoke-Git $api @('add', 'src/main.rs')
Set-File $api 'README.md' "# shop-api`n`nThe shop's HTTP API: carts, orders and payments.`n"
Set-File $api 'src/payments.rs' "pub fn charge(cents: u32) -> bool {`n    cents > 0`n}`n"

# web: its upstream has a commit it has not pulled; a change of its own kept in a stash.
$web = New-Repo 'web' @(
    @{ message = 'Start the shop site'; files = @{ 'index.html' = "<h1>Shop</h1>`n"; 'style.css' = "body { font-family: sans-serif; }`n" } }
)
$other = Join-Path $upstreams 'web-elsewhere'
& git @who clone -q (Join-Path $upstreams 'web.git') $other 2>&1 | Out-Null
Set-File $other 'index.html' "<h1>Shop</h1>`n<p>Free shipping this week.</p>`n"
Invoke-Git $other @('commit', '-q', '-am', 'Say free shipping')
Invoke-Git $other @('push', '-q')
Remove-Item -LiteralPath $other -Recurse -Force
Invoke-Git $web @('fetch', '-q')
Set-File $web 'style.css' "body { font-family: sans-serif; color: #333; }`n"
Invoke-Git $web @('stash', 'push', '-q', '-m', 'darker text')

# docs: clean, up to date.
New-Repo 'docs' @(
    @{ message = 'Write the guide'; files = @{ 'guide.md' = "# Guide`n`nHow to run the shop.`n" } },
    @{ message = 'Add the release notes'; files = @{ 'releases.md' = "# Releases`n`n## 2.5`n`n- Order totals`n" } }
) | Out-Null

# billing: a merge of a branch that changed the same line: a conflict, the merge in progress.
$billing = New-Repo 'billing' @(
    @{ message = 'Start billing'; files = @{ 'rates.toml' = "vat = 0.20`n" } }
)
Invoke-Git $billing @('checkout', '-q', '-b', 'eu-rates')
Set-File $billing 'rates.toml' "vat = 0.21`n"
Invoke-Git $billing @('commit', '-q', '-am', 'EU rate')
Invoke-Git $billing @('checkout', '-q', 'main')
Set-File $billing 'rates.toml' "vat = 0.19`n"
Invoke-Git $billing @('commit', '-q', '-am', 'Local rate')
& git @who -C $billing merge -q eu-rates 2>&1 | Out-Null   # stops at the conflict, as it should
"git-world: shop-api, web, docs, billing under $Dir"
