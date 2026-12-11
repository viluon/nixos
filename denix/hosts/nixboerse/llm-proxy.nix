{ config, lib, pkgs, ... }:
let
  owner = config.myconfig.constants.username;
  inherit (config.users.users.${owner}) home group;
  inherit (config.sops) secrets templates;
  port = 11480;
  baseUrl = "http://127.0.0.1:${toString port}";
  tokenPath = secrets."nixboerse/dbg-ai-playground-token".path;
  shim = pkgs.writers.writePython3 "llm-proxy-shim" { } (builtins.readFile ./llm-proxy/sse-shim.py);

  openaiProvider = "dbg";
  claudeProvider = "dbg-claude";
  gptEfforts = [ "none" "low" "medium" "high" "xhigh" ];
  openaiModels = {
    "gemini-3.1-pro-preview" = [ ];
    "gemini-3.5-flash" = [ ];
    "gemini-3.5-flash-lite" = [ ];
    "gemini-3.6-flash" = [ ];
    "gemini-3.7-flash" = [ ];
    "gemini-3.8-flash" = [ ];
    "gpt-5-mini" = [ "low" "medium" "high" ];
    "gpt-5-nano" = [ "low" "medium" "high" ];
    "gpt-5.3-codex" = gptEfforts;
    "gpt-5.4" = gptEfforts;
    "gpt-5.4-mini" = gptEfforts;
    "gpt-5.5" = gptEfforts;
    "gpt-5.6-luna" = gptEfforts;
    "gpt-5.6-sol" = gptEfforts;
    "gpt-5.6-terra" = gptEfforts;
    "gpt-6-astra" = gptEfforts;
    "gpt-6-luna" = gptEfforts;
    "gpt-6-sol" = gptEfforts;
    "gpt-6.1-sol" = gptEfforts;
    "grok-4.6" = [ "low" "medium" "high" "xhigh" ];
  };
  claudeEfforts = [ "none" "low" "medium" "high" "xhigh" "max" ];
  mandatoryThinkingClaudeEfforts = lib.remove "none" claudeEfforts;
  claudeModels = {
    "claude-4.5-haiku" = [ "none" ];
    "claude-4.6-sonnet" = lib.remove "xhigh" claudeEfforts;
    "claude-4.7-opus" = claudeEfforts;
    "claude-4.8-opus" = claudeEfforts;
    "claude-5-opus" = claudeEfforts;
    "claude-5-sonnet" = claudeEfforts;
    "claude-5.5-haiku" = claudeEfforts;
    "claude-5.5-opus" = mandatoryThinkingClaudeEfforts;
    "claude-5.5-sonnet" = mandatoryThinkingClaudeEfforts;
  };
  hasEffortLevels = lib.any (effort: effort != "none");
  copilotClaudeId = id:
    let parts = lib.splitString "-" id; in
    lib.concatStringsSep "-" [ (lib.elemAt parts 0) (lib.elemAt parts 2) (lib.elemAt parts 1) ];

  copilotEfforts = efforts:
    lib.optionalAttrs (hasEffortLevels efforts) { capabilities.supports.reasoning_effort = efforts; };

  copilotProviders = pkgs.writeText "copilot-providers.json" (builtins.toJSON {
    providers = [
      {
        name = openaiProvider;
        type = "openai";
        wireApi = "completions";
        inherit baseUrl;
        apiKeyCommand = "cat ${tokenPath}";
      }
      {
        name = claudeProvider;
        type = "anthropic";
        inherit baseUrl;
        apiKeyCommand = "cat ${tokenPath}";
      }
    ];
    models =
      lib.mapAttrsToList
        (id: efforts: {
          inherit id;
          provider = openaiProvider;
        } // copilotEfforts efforts)
        openaiModels
      ++ lib.mapAttrsToList
        (id: efforts: {
          inherit id;
          provider = claudeProvider;
          modelId = copilotClaudeId id;
        } // copilotEfforts (lib.remove "none" efforts))
        claudeModels;
  });

  piThinkingLevelMap = efforts:
    let offered = level: if lib.elem level efforts then level else null; in
    {
      off = offered "none";
      minimal = null;
      xhigh = offered "xhigh";
      max = offered "max";
    };

  piModels = pkgs.writeText "pi-models.json" (builtins.toJSON {
    providers = {
      ${openaiProvider} = {
        inherit baseUrl;
        api = "openai-completions";
        apiKey = "!cat ${tokenPath}";
        compat.supportsReasoningEffort = true;
        models = lib.mapAttrsToList
          (id: efforts: {
            inherit id;
            reasoning = hasEffortLevels efforts;
            thinkingLevelMap = piThinkingLevelMap efforts;
          })
          openaiModels;
      };
      ${claudeProvider} = {
        inherit baseUrl;
        api = "anthropic-messages";
        apiKey = "!cat ${tokenPath}";
        models = lib.mapAttrsToList
          (id: efforts: {
            inherit id;
            reasoning = true;
            thinkingLevelMap = piThinkingLevelMap efforts;
            compat.forceAdaptiveThinking = hasEffortLevels efforts;
          })
          claudeModels;
      };
    };
  });
in
{
  sops.secrets = {
    "nixboerse/dbg-ai-playground-endpoint" = { inherit owner; };
    "nixboerse/dbg-ai-playground-token" = { inherit owner; };
  };

  systemd.user.services.llm-proxy-shim = {
    wantedBy = [ "default.target" ];
    unitConfig.ConditionUser = owner;
    serviceConfig = {
      ExecStart = "${shim} ${secrets."nixboerse/dbg-ai-playground-endpoint".path} ${templates.ca-bundle.path} ${toString port}";
      Restart = "on-failure";
    };
  };

  environment.sessionVariables.COPILOT_PROVIDERS_CONFIG = copilotProviders;

  systemd.tmpfiles.settings.pi-models = {
    "${home}/.pi".d = { user = owner; inherit group; mode = "0755"; };
    "${home}/.pi/agent".d = { user = owner; inherit group; mode = "0700"; };
    "${home}/.pi/agent/models.json"."L+".argument = "${piModels}";
  };
}
