#!/bin/bash

# setup.sh - Linux/macOS Setup Script for Docker Services

# Check if Docker is installed
if ! command -v docker &> /dev/null; then
    echo "Docker is not installed. Please install Docker from https://docs.docker.com/get-docker/"
    exit 1
fi

# Check if Docker Compose is available
if ! command -v docker-compose &> /dev/null; then
    echo "Docker Compose is not available. Please install Docker Compose."
    exit 1
fi

echo "Creating folder structure..."

# Create directories
dirs=(
    "crafty-controller/config"
    "crafty-controller/backups"
    "crafty-controller/logs"
    "crafty-controller/npm"
    "crafty-controller/servers"
    "MediaServer/appdata/npm/data"
    "MediaServer/appdata/npm/letsencrypt"
    "MediaServer/appdata/plex"
    "MediaServer/appdata/sonarr"
    "MediaServer/appdata/radarr"
    "MediaServer/appdata/overseerr"
    "MediaServer/appdata/prowlarr"
    "MediaServer/appdata/qbittorrent"
    "Ollama/comfyui_data/models"
    "Ollama/comfyui_data/output"
    "Ollama/comfyui_data/custom_nodes"
    "Ollama/ollama_data"
    "Ollama/webui_data"
)

for dir in "${dirs[@]}"; do
    if [ ! -d "$dir" ]; then
        mkdir -p "$dir"
        echo "Created $dir"
    else
        echo "$dir already exists"
    fi
done

echo "Starting services..."

# Start Crafty Controller
if [ -f "crafty-controller/docker-compose.yaml" ]; then
    echo "Starting Crafty Controller..."
    cd crafty-controller
    docker-compose up -d
    cd ..
else
    echo "docker-compose.yaml not found in crafty-controller"
fi

# Start MediaServer
if [ -f "MediaServer/docker-compose.yaml" ]; then
    echo "Starting MediaServer..."
    cd MediaServer
    docker-compose up -d
    cd ..
else
    echo "docker-compose.yaml not found in MediaServer"
fi

# Start Ollama
if [ -f "Ollama/docker-compose.yaml" ]; then
    echo "Starting Ollama..."
    cd Ollama
    docker-compose up -d
    cd ..
else
    echo "docker-compose.yaml not found in Ollama"
fi

echo "Setup complete! Services are starting in the background."
echo "Check service status with 'docker-compose ps' in each directory."