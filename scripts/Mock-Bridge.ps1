# Local test only. In-memory certificate, synthetic messages, no logs or forwarding.
using namespace System.Security.Cryptography
using namespace System.Security.Cryptography.X509Certificates
using namespace System.Net
using namespace System.Net.Sockets
using namespace System.Net.Security
param([switch]$Reject,[switch]$ReaderOnly)
$ErrorActionPreference='Stop'
$rsa=[RSA]::Create(2048)
$request=[CertificateRequest]::new('CN=localhost',$rsa,[HashAlgorithmName]::SHA256,[RSASignaturePadding]::Pkcs1)
$san=[SubjectAlternativeNameBuilder]::new()
$san.AddDnsName('localhost')
$san.AddIpAddress([IPAddress]::Loopback)
$request.CertificateExtensions.Add($san.Build())
$generated=$request.CreateSelfSigned([DateTimeOffset]::UtcNow.AddHours(-1),[DateTimeOffset]::UtcNow.AddHours(1))
# SChannel needs a key container for the duration of the server session.
$cert=[X509Certificate2]::new($generated.Export([X509ContentType]::Pfx))
$generated.Dispose()
$imap=[TcpListener]::new([IPAddress]::Loopback,0)
$smtp=[TcpListener]::new([IPAddress]::Loopback,0)
function Write-Reply([string]$message){
    $data=[Text.Encoding]::ASCII.GetBytes($message+"`r`n")
    $stream.Write($data,0,$data.Length)
    $stream.Flush()
}
function Read-Command([string]$pattern){
    $line=[Text.StringBuilder]::new()
    do{
        $b=$stream.ReadByte()
        if($b -lt 0 -or $line.Length -gt 8192){throw 'bad line'}
        if($b -ne 13 -and $b -ne 10){[void]$line.Append([char]$b)}
    }while($b -ne 10)
    if($line.ToString() -notmatch $pattern){throw 'unexpected command'}
    return $line.ToString().Split(' ')[0]
}
function Start-Session($listener){
    $task=$listener.AcceptTcpClientAsync()
    if(!$task.Wait(20000)){throw 'timeout'}
    $script:peer=$task.Result
    $peer.ReceiveTimeout=10000
    $peer.SendTimeout=10000
    $script:stream=$peer.GetStream()
}
function Enable-Encryption{
    $ssl=[SslStream]::new($stream)
    $ssl.AuthenticateAsServer($cert)
    $script:stream=$ssl
}
try{
    $imap.Start()
    $smtp.Start()
    $public=$cert.RawData
    if($Reject){
        $other=$request.CreateSelfSigned([DateTimeOffset]::UtcNow.AddHours(-1),[DateTimeOffset]::UtcNow.AddHours(1))
        $public=$other.RawData
        $other.Dispose()
    }
    [Console]::WriteLine("$($imap.LocalEndpoint.Port) $($smtp.LocalEndpoint.Port) $([Convert]::ToBase64String($public))")
    $header="From: Sample <sample@example.org>`r`nSubject: Bridge test`r`nContent-Type: text/html; charset=utf-8`r`n`r`n"
    foreach($step in 'verify','smtp','page','body','send','wrong'){
        if($ReaderOnly -and $step -eq 'send'){break}
        $isMail=$step -in 'send','smtp'
        if($isMail){Start-Session $smtp}else{Start-Session $imap}
        try{
            if($isMail){
                Enable-Encryption
                Write-Reply '220 localhost'
                $null=Read-Command '^EHLO '
                Write-Reply "250-localhost`r`n250 AUTH PLAIN"
                $null=Read-Command '^AUTH PLAIN '
                Write-Reply '235 ok'
                if($step -eq 'send'){
                    $null=Read-Command '^MAIL FROM:<test@example.org>$'
                    Write-Reply '250 ok'
                    $null=Read-Command '^RCPT TO:<test@example.org>$'
                    Write-Reply '250 ok'
                    $null=Read-Command '^DATA$'
                    Write-Reply '354 ok'
                    while((Read-Command '.*') -ne '.'){}
                    Write-Reply '250 ok'
                }
                $null=Read-Command '^QUIT$'
            }else{
                Write-Reply '* OK ready'
                $tag=Read-Command '^pm1 STARTTLS$'
                Write-Reply "$tag OK ready"
                Enable-Encryption
                if($Reject){
                    try{$next=$stream.ReadByte()}catch{$next=-1}
                    if($next -ne -1){throw 'unexpected client data after certificate change'}
                    break
                }
                $tag=Read-Command '^\w+ LOGIN '
                if($step -eq 'wrong'){Write-Reply "$tag NO refused";continue}
                Write-Reply "$tag OK ready"
                if($step -eq 'verify'){
                    $tag=Read-Command '^\w+ LOGOUT$'
                    Write-Reply "* BYE done`r`n$tag OK done"
                }else{
                    $tag=Read-Command '^\w+ EXAMINE "INBOX"$'
                    Write-Reply "* 1 EXISTS`r`n* OK [UIDVALIDITY 72] ready`r`n$tag OK [READ-ONLY] ready"
                    if($step -eq 'page'){
                        $tag=Read-Command '^\w+ UID SEARCH ALL$'
                        Write-Reply "* SEARCH 42`r`n$tag OK done"
                        $tag=Read-Command '^\w+ UID FETCH 42 .*BODY\.PEEK\[HEADER\]'
                        $raw=$header
                        $section='[HEADER]'
                    }else{
                        $tag=Read-Command '^\w+ UID FETCH 42 .*BODY\.PEEK\[\]<0\.8388609>'
                        $raw=$header+'<p>Local test</p>'
                        $section='[]<0>'
                    }
                    Write-Reply "* 1 FETCH (UID 42 FLAGS () BODY$section {$($raw.Length)}`r`n$raw)`r`n$tag OK done"
                }
            }
        }finally{$peer.Dispose()}
    }
}finally{$imap.Stop();$smtp.Stop();$cert.Dispose();$rsa.Dispose()}
