# Maptorium GPS Gate for openSUSE and Fedora, built on the openSUSE Build
# Service. The sources are two tarballs made by packaging/obs/publish.sh:
# the project at a tag, and its crates (cargo vendor), since OBS builds offline.

# Release builds are stripped, so there is nothing to split off.
%global debug_package %{nil}

Name:           maptorium-gps-gate
# publish.sh sets it from Cargo.toml.
Version:        0.1.0
Release:        0
Summary:        NMEA splitter for Maptorium with a tray status icon
License:        MIT OR Apache-2.0
%if 0%{?suse_version}
Group:          Productivity/Scientific/Other
%endif
URL:            https://github.com/gunyakov/maptorium-gps-gate
Source0:        %{name}-%{version}.tar.xz
Source1:        %{name}-%{version}-vendor.tar.xz
ExclusiveArch:  x86_64 aarch64

BuildRequires:  cargo >= 1.88
BuildRequires:  rust >= 1.88
# aws-lc-sys (TLS for the http_json input) compiles C.
BuildRequires:  gcc
BuildRequires:  hicolor-icon-theme
Requires:       hicolor-icon-theme
# The system certificates, for https sources with a real certificate.
Recommends:     ca-certificates

%description
Reads NMEA from one source (a serial GPS, found automatically, a TCP
server, UDP or a log file) and hands it to many programs at once: a TCP
server for Maptorium, UDP, serial ports, a virtual serial port for
programs that only read serial ports, and a log file. The tray icon is
green while NMEA arrives and red when it stops. Settings are changed
through a small HTTP API.

%prep
%setup -q -b 1
mkdir -p .cargo
cp cargo-config.toml .cargo/config.toml

%build
cargo build --release --offline --locked

%install
sh packaging/install-files.sh target/release/%{name} %{buildroot}%{_prefix}

%check
cargo test --release --offline --locked

%files
%license LICENSE-MIT LICENSE-APACHE
%doc README.md
%{_bindir}/%{name}
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/*/apps/%{name}.*

%changelog
