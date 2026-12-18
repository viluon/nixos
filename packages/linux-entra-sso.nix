{ lib
, stdenvNoCC
, fetchFromGitHub
, zip
}:

stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "linux-entra-sso";
  version = "1.14.0";

  src = fetchFromGitHub {
    owner = "siemens";
    repo = "linux-entra-sso";
    rev = "v${finalAttrs.version}";
    hash = "sha256-xEKEZT1pppkW3xyYU4TaldO5Bgatpd9rg31JAfVZDx4=";
  };

  nativeBuildInputs = [ zip ];

  makeFlags = [ "RELEASE_TAG=v${finalAttrs.version}" ];
  buildFlags = [ "package" ];

  installPhase = ''
    runHook preInstall
    install -Dm0644 "build/Linux-Entra-SSO-v${finalAttrs.version}.firefox.xpi" \
      "$out/share/linux-entra-sso/linux-entra-sso.xpi"
    runHook postInstall
  '';

  passthru.extensionId = "linux-entra-sso@example.com";

  meta = {
    description = "Firefox extension for Entra ID SSO via Microsoft Identity Broker";
    homepage = "https://github.com/siemens/linux-entra-sso";
    license = lib.licenses.mpl20;
    platforms = lib.platforms.linux;
  };
})
