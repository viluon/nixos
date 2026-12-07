{ delib, host, ... }:
delib.module {
  name = "home.copilotInstructions";

  options = delib.singleEnableOption host.isLaptop;

  home.ifEnabled.home.file.".copilot/copilot-instructions.md".source = ./copilot-instructions.md;
}
