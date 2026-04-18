# Docker Services Setup

This repository contains Docker Compose configurations for setting up a media server stack, game server management, and AI tools.

## Services

- **Crafty Controller**: Game server management tool.
- **MediaServer**: Media management stack including Plex, Sonarr, Radarr, Overseerr, Prowlarr, and qBittorrent.
- **Ollama**: AI model hosting with ComfyUI for image generation and Open WebUI interface.

## Folder Structure

```
.
├── crafty-controller/
│   ├── config/
│   ├── backups/
│   ├── logs/
│   ├── npm/
│   ├── servers/
│   └── docker-compose.yaml
├── MediaServer/
│   ├── docker-compose.yaml
│   └── appdata/
│       └── npm/
│           ├── data/
│           └── letsencrypt/
│       ├── plex/
│       ├── sonarr/
│       ├── radarr/
│       ├── overseerr/
│       ├── prowlarr/
│       └── qbittorrent/
└── Ollama/
    ├── docker-compose.yaml
    └── comfyui_data/
        ├── models/
        ├── output/
        └── custom_nodes/
    ├── ollama_data/
    └── webui_data/
```

## Setup Instructions

### Prerequisites

- Docker and Docker Compose installed on your system.
- Sufficient disk space for data volumes.

### Running the Setup Script

Run the appropriate setup script for your operating system. This will create any missing folders and start all services.

#### Windows

```powershell
.\setup.ps1
```

#### Linux/macOS

```bash
chmod +x setup.sh
./setup.sh
```

The script will:
- Check for Docker and Docker Compose installation.
- Create the required folder structure if it doesn't exist.
- Start each service in detached mode.

### Manual Setup (Alternative)

If you prefer to set up manually:

1. Create the folder structure using OS-specific commands (see folder structure diagram above).
2. Navigate to each service directory and run `docker-compose up -d`.

   ```bash
   cd crafty-controller && docker-compose up -d && cd ..
   cd MediaServer && docker-compose up -d && cd ..
   cd Ollama && docker-compose up -d && cd ..
   ```

## Accessing the Services

After starting the services, access them via the following URLs (ports may vary based on your docker-compose.yaml):

- **Crafty Controller**: Typically http://localhost:8000
- **MediaServer**:
  - Plex: http://localhost:32400/web
  - Overseerr: http://localhost:5055
  - Sonarr: http://localhost:8989
  - Radarr: http://localhost:7878
  - Prowlarr: http://localhost:9696
  - qBittorrent: http://localhost:8080
- **Ollama**:
  - Open WebUI: http://localhost:3000
  - ComfyUI: http://localhost:8188
  - Ollama API: localhost:11434

Check the individual docker-compose.yaml files for exact port mappings.

## Managing Services

- **View status**: Run `docker-compose ps` in each service directory.
- **Stop services**: Run `docker-compose down` in each service directory.
- **View logs**: Run `docker-compose logs -f` in each service directory.
- **Update services**: Run `docker-compose pull` then `docker-compose up -d` in each service directory.

## Troubleshooting

- Ensure Docker Desktop is running (Windows/Mac) or Docker service is started (Linux).
- If ports are in use, modify the docker-compose.yaml files to use different ports.
- For GPU issues in Ollama/ComfyUI, verify NVIDIA Container Toolkit is installed and configured.
- Check Docker logs with `docker-compose logs` for error details.