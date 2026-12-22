using System;
using System.IO;
using System.Text;
using System.Diagnostics;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Windows;

partial class Gudini {
 static readonly object logLock=new object();
 static string journal=Path.Combine(Path.GetDirectoryName(file),"logs","luma.log");
 static void Log(string text){
  lock(logLock)try{
   Directory.CreateDirectory(Path.GetDirectoryName(journal));
   if(File.Exists(journal)&&new FileInfo(journal).Length>=1048576){
    File.Delete(journal+".1");File.Move(journal,journal+".1");
   }
   File.AppendAllText(journal,DateTimeOffset.Now.ToString("yyyy-MM-dd HH:mm:ss.fff zzz")+"  "+text+Environment.NewLine,Encoding.UTF8);
  }catch(IOException){}catch(UnauthorizedAccessException){}
 }
 static void Failure(string action,Exception ex){
  string summary="ОШИБКА | "+action;
  for(int n=0;ex!=null&&n<5;n++,ex=ex.InnerException){
   summary+=" | "+ex.GetType().Name+" 0x"+ex.HResult.ToString("X8");
   if(ex is WebException)summary+=" "+((WebException)ex).Status;
   if(ex is SocketException)summary+=" "+((SocketException)ex).SocketErrorCode;
   if(ex is System.ComponentModel.Win32Exception)summary+=" Win32="+((System.ComponentModel.Win32Exception)ex).NativeErrorCode;
  }
  Log(summary);
 }
 static void ShowJournal(){ShowDetail(0);}
 static DateTime lastIssue;
 static void CoreMessage(string line,bool x){
  if(line==null)return;
  string msg=line.ToLowerInvariant();
  if(!msg.Contains("error")&&!msg.Contains("fatal")&&!msg.Contains("failed")&&!msg.Contains("warning"))return;
  lock(logLock){
   if(DateTime.UtcNow-lastIssue<TimeSpan.FromSeconds(4))return;
   lastIssue=DateTime.UtcNow;
   string kind="ошибка ядра";
   foreach(var token in new[]{"certificate","reality","invalid user","no route","network is unreachable","address already in use","timeout","connection reset","connection refused","dns","access is denied","handshake","tls","xhttp","tun","configuration","warning"})
    if(msg.Contains(token)){kind=token;break;}
   Log((x?"Xray":"sing-box")+" | "+kind);
  }
 }
 const string wh="winhttp.dll";
 [DllImport(wh,CharSet=CharSet.Unicode,SetLastError=true)]static extern IntPtr WinHttpOpen(string agent,int access,string proxy,string bypass,int flags);
 [DllImport(wh,CharSet=CharSet.Unicode,SetLastError=true)]static extern IntPtr WinHttpConnect(IntPtr session,string host,ushort port,int reserved);
 [DllImport(wh,CharSet=CharSet.Unicode,SetLastError=true)]static extern IntPtr WinHttpOpenRequest(IntPtr connection,string verb,string path,string version,string referer,IntPtr accept,int flags);
 [DllImport(wh,SetLastError=true)]static extern bool WinHttpSetTimeouts(IntPtr h,int dns,int connect,int send,int receive);
 [DllImport(wh,SetLastError=true)]static extern bool WinHttpSetOption(IntPtr h,int option,ref int value,int size);
 [DllImport(wh,CharSet=CharSet.Unicode,SetLastError=true)]static extern bool WinHttpSendRequest(IntPtr h,string headers,int count,IntPtr data,int len,int total,IntPtr context);
 [DllImport(wh,SetLastError=true)]static extern bool WinHttpReceiveResponse(IntPtr h,IntPtr empty);
 [DllImport(wh,CharSet=CharSet.Unicode,SetLastError=true)]static extern bool WinHttpQueryHeaders(IntPtr h,int level,string name,StringBuilder value,ref int length,IntPtr index);
 [DllImport(wh,SetLastError=true)]static extern bool WinHttpReadData(IntPtr h,byte[] buf,int size,out int read);
 [DllImport(wh)]static extern bool WinHttpCloseHandle(IntPtr h);
 sealed class WinHttpFailure:FormatException{
  public readonly int Code;
  public WinHttpFailure(int code,string message):base(message){Code=code;}
 }
 static void Check(bool success,string stage,bool report=true){
  if(success)return;
  int code=Marshal.GetLastWin32Error();
  if(report)Log("ОШИБКА | WinHTTP | "+stage+" | "+code);
  string reason=code==12175?"Ошибка сертификата или TLS.":code==12002?"Истекло время ожидания.":code==12030?"Соединение прервано.":code==12007?"Домен не найден.":"Сбой обмена с сервером.";
  throw new WinHttpFailure(code,"WinHTTP "+code+" ("+stage+"). "+reason+" Подробности в журнале.");
 }
 static string Field(IntPtr h,int level,string name,bool report=true){
  var value=new StringBuilder(16384);int size=value.Capacity*2;
  if(WinHttpQueryHeaders(h,level,name,value,ref size,IntPtr.Zero))return value.ToString();
  if(Marshal.GetLastWin32Error()!=12150)Check(false,"заголовки",report);
  return null;
 }
 static List<string> NativeFetch(Uri url){
  IntPtr zero=IntPtr.Zero,session=zero,connection=zero,h=zero;
  try{
   var req=Request(url);
   session=WinHttpOpen(req.UserAgent,4,null,null,0);
   Check(session!=zero,"сеанс");
   Check(WinHttpSetTimeouts(session,10000,15000,15000,15000),"таймер");
   int http2=1;
   WinHttpSetOption(session,133,ref http2,4);
   connection=WinHttpConnect(session,url.IdnHost,(ushort)url.Port,0);
   Check(connection!=zero,"подключение");
   string headers="Accept: "+req.Accept+"\r\nAccept-Encoding: identity\r\n";
   foreach(string key in new[]{"x-hwid","x-device-os","x-ver-os","x-device-model"})headers+=key+": "+req.Headers[key]+"\r\n";
   for(int hop=0;hop<=4;hop++){
    if(h!=zero)WinHttpCloseHandle(h);
    h=WinHttpOpenRequest(connection,"GET",url.PathAndQuery,null,null,zero,0x800000);
    Check(h!=zero,"запрос");
    int disable=1|2|4;
    Check(WinHttpSetOption(h,63,ref disable,4),"политика запроса");
    Check(WinHttpSendRequest(h,headers,headers.Length,zero,0,0,zero),"отправка");
    Check(WinHttpReceiveResponse(h,zero),"получение");
    int code=int.Parse(Field(h,19,null));
    Log("Подписка | WinHTTP | HTTP "+code);
    if(code==301||code==302||code==303||code==307||code==308){url=Redirect(url,Field(h,33,null));continue;}
    var fields=new WebHeaderCollection();
    foreach(string key in new[]{"x-hwid-limit-exceeded","x-hwid-not-supported"})fields[key]=Field(h,65535,key)??"";
    string error=ResponseError(code,fields);
    if(error!=null){Log(error);throw new FormatException(error);}
    using(var m=new MemoryStream()){
     byte[] buf=new byte[8192];int n;
     do{
      Check(WinHttpReadData(h,buf,buf.Length,out n),"чтение");
      Require(m.Length+n<=1048576,"Подписка больше 1 МБ.");m.Write(buf,0,n);
     }while(n>0);
     receivedInterval=IntervalHours(Field(h,65535,"profile-update-interval"));
     Metadata(Field(h,65535,"profile-title"),Field(h,65535,"subscription-userinfo"));
     return Decode(Encoding.UTF8.GetString(m.ToArray()));
    }
   }
   throw new FormatException("Слишком много перенаправлений.");
  }finally{
   if(h!=zero)WinHttpCloseHandle(h);
   if(connection!=zero)WinHttpCloseHandle(connection);
   if(session!=zero)WinHttpCloseHandle(session);
  }
 }
 static List<string> Fetch(Uri url){
  Log("Подписка | HTTPS | запрос");
  try{return NativeFetch(url);}
  catch(WinHttpFailure e){
   // Retry transport failures only. Never retry a rejected subscription or TLS certificate.
   if(e.Code!=12002&&e.Code!=12029&&e.Code!=12030&&e.Code!=12031&&e.Code!=12152)throw;
   Log("Повтор загрузки через HTTPS");
   return ManagedFetch(url);
  }
 }
}
partial class Gudini {
 // Copy only known event identifiers and numbers. Never include a raw log line.
 static string ConnectionReport(string newestFirst){
  var events=new List<string>();
  bool found=false;
  foreach(string line in newestFirst.Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries)){
   if(line.Contains("Подключение VPN | ")){found=true;break;}
   if(line.Contains("Запуск Gudini"))break;
   if(events.Count>=40)continue;
   foreach(string stage in new[]{"Маршрут сервера выбран до TUN","Автовыбор маршрута сервера","маршрут вне адаптера","Проверка HTTPS до TUN","Нет ответа через сервер до запуска TUN","Проверка сервера до TUN","Проверка до TUN успешна","Проверка до TUN не пройдена",
     "Повтор с другим IP до TUN","Проверка соединения","Повтор TUN","Доступ через VPN проверен",
     "Прокси отвечает, трафик TUN не проходит","Нет ответа через VPN от обоих проверочных сайтов",
     "Разрыв VPN","DNS сервера VPN","Порт прокси","Локальный прокси запущен","Туннель запущен","Проверка TUN","Проверка прокси","Фоновый запуск VPN","Остановка VPN"}){
    if(line.Contains(stage)){events.Add(stage);break;}
   }
   if(line.Contains("Транспорт | ")){
    foreach(string type in new[]{"TCP","RAW","XHTTP","SPLITHTTP","GRPC","WS","HTTP","HTTPUPGRADE","H2"})
     if(line.Contains("Транспорт | "+type+" / "))events.Add(type+(line.Contains(" / REALITY")?" REALITY":line.Contains(" / TLS")?" TLS":""));
   }
   var code=System.Text.RegularExpressions.Regex.Match(line,@"(Подключение не выполнено \| код |Win32=|WinHTTP \| [^|]+ \| |HTTPS через (?:прокси|TUN) \| HTTP )(\d{1,8})$");
   if(code.Success)events.Add((code.Groups[1].Value.StartsWith("Подключение")?"Код Gudini ":line.Contains("WinHTTP")?"WinHTTP ":line.Contains("Win32=")?"Win32 ":line.Contains("через TUN")?"TUN HTTP ":"Прокси HTTP ")+code.Groups[2].Value);
   foreach(string kind in new[]{"certificate","reality","invalid user","no route","network is unreachable","address already in use","timeout","connection reset","connection refused","dns","access is denied","handshake","tls","xhttp","tun","configuration","warning","ошибка ядра"})
    if(line.EndsWith("sing-box | "+kind)||line.EndsWith("Xray | "+kind)){events.Add("Ядро · "+kind);break;}
   foreach(var status in Enum.GetNames(typeof(WebExceptionStatus)))if(line.EndsWith(" "+status))events.Add(status);
  }
  events.Reverse();
  return "Gudini 1.7 · сборка 20 · "+Edition+Environment.NewLine+"Текущие настройки · "+NetworkLabel()+" · DNS "+resolverNames[Net.Resolver]+
   " · RU "+Net.Ru+" · AI "+Net.Ai+" · Kill Switch "+Net.Kill+" · правил "+(ActiveRoute.custom?ActiveRoute.entries.Count:0)+Environment.NewLine+
   (found?String.Join(Environment.NewLine,events):"Нет полной попытки подключения в последних записях.");
 }
}
