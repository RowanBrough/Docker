# setup.ps1 - Windows Setup Script for Docker Services

# Check if Docker is installed
if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    Write-Host "Docker is not installed. Please install Docker Desktop from https://www.docker.com/products/docker-desktop"
    exit 1
}

# Check if Docker Compose is available
if (-not (Get-Command docker-compose -ErrorAction SilentlyContinue)) {
    Write-Host "Docker Compose is not available. Please ensure Docker Desktop includes Compose."
    exit 1
}

Write-Host "Creating folder structure..."

# Create directories
$dirs = @(
    "crafty-controller/config",
    "crafty-controller/backups",
    "crafty-controller/logs",
    "crafty-controller/npm",
    "crafty-controller/servers",
    "MediaServer/appdata/npm/data",
    "MediaServer/appdata/npm/letsencrypt",
    "MediaServer/appdata/plex",
    "MediaServer/appdata/sonarr",
    "MediaServer/appdata/radarr",
    "MediaServer/appdata/overseerr",
    "MediaServer/appdata/prowlarr",
    "MediaServer/appdata/qbittorrent",
    "Ollama/comfyui_data/models",
    "Ollama/comfyui_data/output",
    "Ollama/comfyui_data/custom_nodes",
    "Ollama/ollama_data",
    "Ollama/webui_data"
)

foreach ($dir in $dirs) {
    if (-not (Test-Path $dir)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        Write-Host "Created $dir"
    } else {
        Write-Host "$dir already exists"
    }
}

Write-Host "Starting services..."

# Start Crafty Controller
if (Test-Path "crafty-controller/docker-compose.yaml") {
    Write-Host "Starting Crafty Controller..."
    Push-Location crafty-controller
    docker-compose up -d
    Pop-Location
} else {
    Write-Host "docker-compose.yaml not found in crafty-controller"
}

# Start MediaServer
if (Test-Path "MediaServer/docker-compose.yaml") {
    Write-Host "Starting MediaServer..."
    Push-Location MediaServer
    docker-compose up -d
    Pop-Location
} else {
    Write-Host "docker-compose.yaml not found in MediaServer"
}

# Start Ollama
if (Test-Path "Ollama/docker-compose.yaml") {
    Write-Host "Starting Ollama..."
    Push-Location Ollama
    docker-compose up -d
    Pop-Location
} else {
    Write-Host "docker-compose.yaml not found in Ollama"
}

Write-Host "Setup complete! Services are starting in the background."
Write-Host "Check service status with 'docker-compose ps' in each directory."