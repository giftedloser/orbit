# What scripts\package.ps1 builds for Orbit's installer.
@{
    name     = "Orbit"
    manifest = "Cargo.toml"
    crates   = @("-p", "orbit", "-p", "orbit-cli")
    exe      = "orbit-app.exe"
}
