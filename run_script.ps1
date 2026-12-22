
$ErrorActionPreference = "Stop"

Set-Location "C:\dev\nexus"

# Configure peer connection
$env:ORBIT_MCP_URL = "http://127.0.0.1:8000/mcp"

Write-Host "`nStarting Nexus..." -ForegroundColor Green
Write-Host "Orbit MCP: $env:ORBIT_MCP_URL"

cargo run
