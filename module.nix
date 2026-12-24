self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.dash;
  inherit (lib)
    escapeShellArgs
    getExe
    mkEnableOption
    mkIf
    mkOption
    optional
    types
    ;

  toml = pkgs.formats.toml { };
  settings = toml.generate "config.toml" cfg.settings;
in
{
  _class = "hjem";

  options.programs.dash = {
    enable = mkEnableOption "dash";

    package = mkOption {
      type = types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
    };

    settings = mkOption {
      inherit (toml) type;
      default = { };
      description = "Contents of config.toml";
    };

    agent = {
      enable = mkEnableOption "pushing quotas, notifications, lyrics and vitals to a dashboard";

      host = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "ssh host running the dashboard, this machine if null";
      };
    };
  };

  config = mkIf cfg.enable {
    packages = [ cfg.package ];

    systemd.services.dash-agent = mkIf cfg.agent.enable {
      after = [ "graphical-session.target" ];
      partOf = [ "graphical-session.target" ];
      wantedBy = [ "graphical-session.target" ];

      environment.SHELL = "/bin/sh";
      path = [
        "/run/current-system/sw"
        pkgs.openssh
        pkgs.playerctl
      ];
      restartTriggers = [ settings ];

      serviceConfig = {
        ExecStart = escapeShellArgs (
          [
            (getExe cfg.package)
            "agent"
          ]
          ++ optional (cfg.agent.host != null) cfg.agent.host
        );
        Restart = "always";
        RestartSec = 10;
      };
    };

    xdg.config.files = mkIf (cfg.settings != { }) {
      "dash/config.toml".source = settings;
    };
  };
}
