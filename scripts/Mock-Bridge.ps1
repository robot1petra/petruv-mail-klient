# Local test only. In-memory certificate, synthetic messages, no logs or forwarding.
using namespace System.Security.Cryptography
using namespace System.Security.Cryptography.X509Certificates
using namespace System.Net
using namespace System.Net.Sockets
using namespace System.Net.Security
param([switch]$Reject,[switch]$ReaderOnly,[switch]$Paging,[switch]$CheckA0,[switch]$Recovery,
      [ValidateSet('Accept','Drop')][string]$Submission)
if($Submission){
    if($Reject -or $ReaderOnly -or $Paging -or $CheckA0 -or !$Recovery){throw 'Invalid submission simulation'}
    $ReaderOnly=$true # Reuse the same synthetic inbox and recovery sequence.
}
if($Recovery -and (!$ReaderOnly -or $Paging -or $Reject)){throw 'Recovery requires reader mode'}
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
    $header="From: Sample <sample@example.org>`r`nTo: alias@work.example`r`nSubject: Bridge test`r`nContent-Type: text/html; charset=utf-8`r`n`r`n"
    if($Recovery -and $CheckA0){$header=$header.Replace("Subject: Bridge test","Reply-To: sample@examp1e.org`r`nSubject: Bridge test")}
    if($CheckA0){$header=$header.Replace('Subject: Bridge test',"Cc: office@work.example`r`nSubject: Bridge test")}
    $single='("TEXT" "HTML" ("CHARSET" "utf-8") NIL NIL "7BIT" 21 1)'
    $mixed='((("TEXT" "PLAIN" ("CHARSET" "utf-8") NIL NIL "7BIT" 8 1)("TEXT" "HTML" ("CHARSET" "utf-8") NIL NIL "7BIT" 17 1) "ALTERNATIVE")("APPLICATION" "PDF" ("NAME" "Agenda.pdf") NIL NIL "BASE64" 24000000 NIL ("ATTACHMENT" ("FILENAME" "Agenda.pdf"))) "MIXED")'
    $bodyHtml=if($CheckA0){'<p>Local test</p><p style="color:white;background-color:white">HIDDEN-SAMPLE</p><p hidden>PRIVATE</p><form><input autocomplete="cc-number" value="SYNTHETIC-ONLY"></form><blockquote>QUOTE</blockquote>'}else{'<p>Local test</p>'}
    $mixed=$mixed.Replace('"7BIT" 17 1',('"7BIT" '+$bodyHtml.Length+' 1'))
    $steps=if($Paging){'first','second','stale','fresh','freshBody','changedAgain'}
    elseif($ReaderOnly){'verify','smtp','page','reset','reloaded','body'}
    else{'verify','smtp','page','body','alias','send','wrong'}
    if($Recovery){$steps+='reloaded','body'}
    if($Submission){$steps+='temporary','rejected',$Submission}
    $interruptions=0
    foreach($step in $steps){
        $delivery=$step -in 'temporary','rejected','Accept','Drop'
        if($delivery){
            # Only a new explicit action may open another SMTP connection.
            if([Console]::ReadLine() -cne 'attempt' -or $smtp.Pending()){throw 'Unexpected submission'}
            [Console]::WriteLine('ready-attempt')
        }
        $isMail=$delivery -or $step -in 'send','smtp','alias'
        if($isMail){Start-Session $smtp}else{Start-Session $imap}
        try{
            if($isMail){
                Enable-Encryption
                Write-Reply '220 localhost'
                $null=Read-Command '^EHLO '
                Write-Reply "250-localhost`r`n250 AUTH PLAIN"
                $null=Read-Command '^AUTH PLAIN '
                Write-Reply '235 ok'
                if($delivery -or $step -in 'send','alias'){
                    $sender=if($delivery){'office@work.example'}elseif($step -eq 'alias'){'alias@work.example'}else{'test@example.org'}
                    $null=Read-Command ('^MAIL FROM:<'+[regex]::Escape($sender)+'>$')
                    Write-Reply '250 ok'
                    if($delivery){$null=Read-Command '^RCPT TO:<sample@example\.org>$'}
                    else{$null=Read-Command '^RCPT TO:<test@example\.org>$'}
                    Write-Reply '250 ok'
                    $null=Read-Command '^DATA$'
                    Write-Reply '354 ok'
                    $null=Read-Command ('^From: '+[regex]::Escape($sender)+'$')
                    while((Read-Command '.*') -ne '.'){}
                    if($delivery){
                        [Console]::WriteLine("submitted-$step")
                        if($step -eq 'temporary'){Write-Reply '451 unavailable';continue}
                        if($step -eq 'rejected'){Write-Reply '550 refused';continue}
                        if($step -eq 'Drop'){continue}
                    }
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
                    if($Paging){
                        $validity=if($step -in 'first','second'){72}elseif($step -eq 'changedAgain'){74}else{73}
                        Write-Reply "* 51 EXISTS`r`n* OK [UIDVALIDITY $validity] ready`r`n$tag OK [READ-ONLY] ready"
                        if($step -in 'stale','changedAgain'){
                            # The client must close without fetching any reused UID.
                            try{$next=$stream.ReadByte()}catch{$next=-1}
                            if($next -ne -1){throw 'unexpected fetch after UIDVALIDITY changed'}
                            continue
                        }
                        if($step -eq 'freshBody'){
                            $tag=Read-Command '^\w+ UID FETCH 51 \(UID BODY\.PEEK\[1\]<0\.8388609>\)$'
                            $raw='<p>New generation</p>'
                            Write-Reply "* 1 FETCH (UID 51 FLAGS () BODY[1]<0> {$($raw.Length)}`r`n$raw)`r`n$tag OK done"
                            continue
                        }
                        if($step -eq 'second'){
                            $tag=Read-Command '^\w+ UID SEARCH CHARSET UTF-8 TEXT "test" UID 1:1$'
                            Write-Reply "* SEARCH 1`r`n$tag OK done"
                            $expected='1'
                            $ids=1
                        }else{
                            $tag=Read-Command '^\w+ UID SEARCH CHARSET UTF-8 TEXT "test" ALL$'
                            Write-Reply "* SEARCH $(1..51 -join ' ')`r`n$tag OK done"
                            $expected=51..2 -join ','
                            $ids=2..51
                        }
                        $tag=Read-Command ('^\w+ UID FETCH '+$expected+' \(UID FLAGS BODYSTRUCTURE BODY\.PEEK\[HEADER\]\)$')
                        $batch=[Text.StringBuilder]::new()
                        foreach($uid in $ids){
                            $raw=$header.Replace("Bridge test","Test $validity-$uid")
                            $flags=if($uid -eq 2){'\Seen'}else{''}
                            [void]$batch.Append("* $uid FETCH (UID $uid FLAGS ($flags) BODYSTRUCTURE $single BODY[HEADER] {$($raw.Length)}`r`n$raw)`r`n")
                        }
                        Write-Reply "$batch$tag OK done"
                        continue
                    }
                    $validity=if($ReaderOnly -and $step -in 'reset','reloaded','body'){73}else{72}
                    Write-Reply "* 1 EXISTS`r`n* OK [UIDVALIDITY $validity] ready`r`n$tag OK [READ-ONLY] ready"
                    if($step -eq 'reset'){
                        try{$next=$stream.ReadByte()}catch{$next=-1}
                        if($next -ne -1){throw 'unexpected read after generation change'}
                        continue
                    }
                    if($step -eq 'reloaded'){$header=$header.Replace("Bridge test","Replacement message")}
                    if($step -in 'page','reloaded'){
                        $tag=Read-Command '^\w+ UID SEARCH ALL$'
                        Write-Reply "* SEARCH 42`r`n$tag OK done"
                        $tag=Read-Command '^\w+ UID FETCH 42 \(UID FLAGS BODYSTRUCTURE BODY\.PEEK\[HEADER\]\)$'
                        $raw=$header
                        $section="STRUCTURE $mixed BODY[HEADER]"
                    }else{
                        $tag=Read-Command '^\w+ UID FETCH 42 \(UID BODY\.PEEK\[1\.2\]<0\.8388609>\)$'
                        $raw=$bodyHtml
                        $section='[1.2]<0>'
                    }
                    Write-Reply "* 1 FETCH (UID 42 FLAGS () BODY$section {$($raw.Length)}`r`n$raw)`r`n$tag OK done"
                }
            }
        }finally{$peer.Dispose()}
        if($Recovery -and $interruptions -lt 2 -and $step -in 'reloaded','body'){
            $port=$imap.LocalEndpoint.Port
            $imap.Stop()
            [Console]::WriteLine("down-$step")
            # The UI driver closes this pipe on failure. Never accept a command or port from it.
            if([Console]::ReadLine() -cne 'resume'){throw 'Missing recovery signal'}
            $imap=[TcpListener]::new([IPAddress]::Loopback,$port)
            $imap.Start()
            [Console]::WriteLine("ready-$step")
            $interruptions++
        }
    }
    if($Submission){
        if([Console]::ReadLine() -cne 'finish' -or $smtp.Pending() -or $imap.Pending()){
            throw 'Unexpected retry or extra connection'
        }
        [Console]::WriteLine('done-once')
    }
}finally{$imap.Stop();$smtp.Stop();$cert.Dispose();$rsa.Dispose()}
