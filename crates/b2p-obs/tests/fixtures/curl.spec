#
# spec file for package curl
#
Name:           curl
Version:        8.23.0
Release:        0
Summary:        A Tool for Transferring Data from URLs
License:        curl
Group:          Productivity/Networking/Web/Utilities
URL:            https://curl.se/
Source:         https://curl.se/download/%{name}-%{version}.tar.xz
Patch0:         curl-CVE-2024-1001.patch
Patch1:         curl-fix-ftp.patch
BuildRequires:  libopenssl-devel
BuildRequires:  zlib-devel

%description
curl is a command line tool for transferring data with URL syntax.

%prep
%setup -q
%patch0 -p1
%patch1 -p1

%build
%configure --with-openssl
%make_build

%files
%license COPYING
%{_bindir}/curl
