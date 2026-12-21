using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Net.NetworkInformation;
using System.Threading;
using System.Threading.Tasks;
using System.Web;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;

partial class Gudini {
 public class Node : INotifyPropertyChanged {
  public int Index,Port;
  public string Region="XX",Protocol="VLESS",FavoriteId="";
  public double MinRow {get{return prefs.Cards?96:0;}}
  public double FlagW {get{return prefs.Cards?54:39;}}
  public double FlagH {get{return prefs.Cards?38:28;}}
  public double NameSize {get{return prefs.Cards?18:15;}}
  public GridLength FlagWidth {get{return new GridLength(prefs.Flags?(prefs.Cards?74:58):0);}}
  public Visibility FlagVisible {get{return prefs.Flags?Visibility.Visible:Visibility.Collapsed;}}
  public Visibility DetailVisible {get{return prefs.Compact?Visibility.Collapsed:Visibility.Visible;}}
  public Visibility BarsVisible {get{return prefs.Bars?Visibility.Visible:Visibility.Collapsed;}}
  public Thickness RowPadding {get{return new Thickness(16,prefs.Compact?8:11,16,prefs.Compact?8:11);}}
  public System.Windows.Media.Brush Flag {get;set;}
  public string Number {get{return (Index+1).ToString("00");}}
  public string Name {get;set;}
  public string Host {get;set;}
  public string Detail {get;set;}
  public int Delay=-2;
  public int ManualVersion;
  public string PingText {get{return Delay==-2?"…":Delay<0?"Нет ответа":Delay==0?"<1 мс":Delay+" мс";}}
  public string CardPing {get{return Delay==-1?"—":PingText;}}
  public string Tint {get{return Tone(Delay<0?"#A59ABF":Delay<100?"#DBC8FF":Delay<200?"#BE9FFF":"#A99BC4").ToString();}}
  public string Bars {get{return Delay<0?"M0 8 H11 V10 H0Z":"M0 9 h3 v4 h-3 Z"+(Delay<200?" M5 5 h3 v8 h-3 Z":"")+(Delay<100?" M10 1 h3 v12 h-3 Z":"");}}
  public event PropertyChangedEventHandler PropertyChanged;
  public void Set(int ms){
   Delay=ms;
   if(PropertyChanged!=null)PropertyChanged(this,new PropertyChangedEventArgs(null));
  }
  public Node(string raw,int i){
   Index=i;Name="Ошибка ссылки";Detail="Проверьте параметры сервера";Host="";
   Uri u;
   if(!Uri.TryCreate(raw,UriKind.Absolute,out u)||u.Scheme!="vless"||u.Port<1||u.Host.Length==0)return;
   try{
    string title=u.Fragment.Length>1?Uri.UnescapeDataString(u.Fragment.Substring(1)).Trim():"";
    Region=Country(ref title);Flag=FlagFor(Region);
    Host=u.DnsSafeHost;Port=u.Port;
    Name=String.IsNullOrWhiteSpace(title)||title==u.Authority||title==Host?"Сервер № "+(i+1):title.Replace("\n"," ").Replace("\r"," ");
    var q=HttpUtility.ParseQueryString(u.Query);
    Protocol="VLESS · "+(q["type"]??"tcp").ToUpperInvariant();
    FavoriteId=FavoriteKey(u);
    Detail=(q["type"]??"tcp").ToUpperInvariant()+"   ·   "+(q["security"]??"none").ToUpperInvariant();
   }catch{Host="";}
  }
 }
 static List<Node> all=new List<Node>();
 static ListBox rows;
 static TextBox search;
 static Button probe,sort;
 static Button pingCurrent;
 static Node probingNode;
 static TextBlock last;
 static DispatcherTimer minute;
 static int selected=-1,revision;
 static bool refreshing,rendering,descending,testing;
 static string direct;
 static void InitServers(bool test){
  testing=test;
  rows=Find<ListBox>("Rows");search=Find<TextBox>("Search");last=Find<TextBlock>("Last");
  probe=Find<Button>("Probe");sort=Find<Button>("Sort");
  pingCurrent=Find<Button>("PingCurrent");
  pingCurrent.Click+=(s,e)=>MeasureCurrent(true);
  InitCardView();
  minute=new DispatcherTimer{Interval=TimeSpan.FromMinutes(1)};
  minute.Tick+=(s,e)=>Measure();
  probe.Click+=(s,e)=>{minute.Stop();if(prefs.AutoPing)minute.Start();Measure(true);};
  sort.Click+=(s,e)=>{descending=!descending;if(prefs.RememberOrder){prefs.Reverse=descending;SaveSettings();}RenderRows();};
  search.TextChanged+=(s,e)=>RenderRows();
  Find<Button>("Reset").Click+=(s,e)=>{search.Clear();search.Focus();};
  rows.SelectionChanged+=(s,e)=>{
   var node=rows.SelectedItem as Node;
   if(rendering||editing||node==null||links.Count==0||node.Index==selected)return;
   SelectServer(node.Index);
  };
  ReplaceRows(null);
 }
 static void ReplaceRows(string single){
  probingNode=null;
  revision++;minute.Stop();refreshing=false;direct=single;
  all=single!=null?new List<Node>{new Node(single,0)}:links.Select((x,i)=>new Node(x,i)).ToList();
  search.Clear();RenderRows();
  UpdateReloadButton();
  probe.IsEnabled=all.Count>0;
  last.Text=PingMode+"   ·   "+(prefs.AutoPing?"Автообновление раз в минуту":"Ручное обновление");
  if(!testing&&all.Count>0){
   if(prefs.AutoPing){
    minute.Start();
    int stamp=revision;
    win.Dispatcher.BeginInvoke(new Action(()=>{if(stamp==revision&&prefs.AutoPing)Measure();}));
   }
  }
 }
 static void RenderRows(){
  string term=search.Text.Trim();
  Find<TextBlock>("Placeholder").Visibility=search.Text.Length==0?Visibility.Visible:Visibility.Collapsed;
  Find<Button>("Reset").Visibility=search.Text.Length==0?Visibility.Collapsed:Visibility.Visible;
  var visible=all.Where(x=>(prefs.Cards&&CountryName(x.Region).IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0)||x.Name.IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0||x.Host.IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0||x.Detail.IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0);
  var list=visible.OrderBy(PingOrder).ToList();
  rendering=true;
  rows.ItemsSource=list;
  rows.SelectedItem=list.FirstOrDefault(x=>x.Index==(direct==null?selected:0));
  rendering=false;
  RenderGroups(list);
  sort.Content=descending?"По пингу  ↓":"По пингу  ↑";
  sort.ToolTip=descending?"От большего к меньшему. Нажмите, чтобы начать с меньшего.":"От меньшего к большему. Нажмите, чтобы начать с большего.";
  sort.IsEnabled=all.Count>1;
  Find<TextBlock>("Count").Text=list.Count==all.Count?list.Count.ToString():list.Count+" / "+all.Count;
  Find<System.Windows.Controls.Border>("Empty").Visibility=list.Count==0?Visibility.Visible:Visibility.Collapsed;
  Find<TextBlock>("EmptyTitle").Text=all.Count>0?"Ничего не найдено":"Добавьте серверы";
  Find<TextBlock>("EmptyHint").Text=all.Count>0?"Попробуйте другое название или адрес.":"Откройте «Подписки» и добавьте ключ VLESS или ссылку на подписку.";
 }
 sealed class PingRoute {
  public readonly IPAddress Target;
  public readonly string Adapter;
  public PingRoute(IPAddress ip,string adapter){Target=ip;Adapter=adapter;}
 }
 static bool DirectPing {get{return session!=null&&session.UsesTun;}}
 static string PingMode {get{return DirectPing?"TCP напрямую":"ICMP";}}
 static void ResetMeasurements(){
  revision++;probingNode=null;refreshing=false;probe.IsEnabled=all.Count>0;
  last.Text=PingMode+"   ·   "+(prefs.AutoPing?"Автообновление раз в минуту":"Ручное обновление");
 }
 static async Task<int> DirectDelay(IPAddress address,int port,string adapter){
  var net=NetworkInterface.GetAllNetworkInterfaces().FirstOrDefault(n=>n.Name==adapter&&n.Name!="Gudini"&&n.OperationalStatus==OperationalStatus.Up);
  if(net==null)return -1;
  bool v4=address.AddressFamily==AddressFamily.InterNetwork;
  var props=net.GetIPProperties();
  int index=v4?props.GetIPv4Properties().Index:props.GetIPv6Properties().Index;
  if(index<=0)return -1;
  using(var tcp=new TcpClient(address.AddressFamily)){
   // IP_UNICAST_IF uses network byte order. IPV6_UNICAST_IF uses host byte order.
   tcp.Client.SetSocketOption(v4?SocketOptionLevel.IP:SocketOptionLevel.IPv6,(SocketOptionName)31,v4?IPAddress.HostToNetworkOrder(index):index);
   var clock=System.Diagnostics.Stopwatch.StartNew();
   var connect=tcp.ConnectAsync(address,port);
   if(await Task.WhenAny(connect,Task.Delay(prefs.LongTimeout?3000:1500)).ConfigureAwait(false)!=connect){
    tcp.Close();
    try{await connect.ConfigureAwait(false);}catch{}
    return -1;
   }
   await connect.ConfigureAwait(false);
   clock.Stop();
   var local=((IPEndPoint)tcp.Client.LocalEndPoint).Address;
   if(!props.UnicastAddresses.Any(a=>a.Address.Equals(local)))return -1;
   return (int)Math.Ceiling(clock.Elapsed.TotalMilliseconds);
  }
 }
 static Task<int> MeasureNode(Node node){
  var route=DirectPing?session.pingRoute:null;
  if(stopping||DirectPing&&(route==null||session.status!=1))return Task.FromResult(-1);
  bool current=node.Index==Math.Max(0,selected);
  if(route!=null&&!current&&Net.Kill)return Task.FromResult(-1);
  string host=node.Host;
  return Task.Run(()=>Echo(host,route,node.Port,current));
 }
 static async Task<int> Echo(string host,PingRoute route=null,int port=0,bool current=false){
  if(String.IsNullOrWhiteSpace(host))return -1;
  try{
   IPAddress address;
   if(route!=null&&current)address=route.Target;
   else if(!IPAddress.TryParse(host,out address)){
    var dns=Dns.GetHostAddressesAsync(host);
    if(await Task.WhenAny(dns,Task.Delay(1200)).ConfigureAwait(false)!=dns)return -1;
    address=(await dns.ConfigureAwait(false)).OrderBy(a=>a.AddressFamily==System.Net.Sockets.AddressFamily.InterNetwork?0:1).First();
   }
   if(route!=null)return await DirectDelay(address,port,route.Adapter).ConfigureAwait(false);
   using(var ping=new Ping()){
    var result=await ping.SendPingAsync(address,prefs.LongTimeout?3000:1500).ConfigureAwait(false);
    return result.Status==IPStatus.Success?(int)result.RoundtripTime:-1;
   }
  }catch{return -1;}
 }
 static async void MeasureCurrent(bool manual=false){
  if(config==null||probingNode!=null||all.Count==0||stopping||DirectPing&&session.status!=1)return;
  if(!manual&&prefs.PauseHidden&&!win.IsVisible)return;
  var node=all[Math.Max(0,selected)];
  if(manual)HideRefreshNotice();
  probingNode=node;
  node.ManualVersion++;
  Details();
  int stamp=revision;
  var echo=MeasureNode(node);
  await Task.Delay(250).ConfigureAwait(false);
  int ms=await echo.ConfigureAwait(false);
  if(win.Dispatcher.HasShutdownStarted)return;
  try{await win.Dispatcher.InvokeAsync(()=>{
   if(closing||stamp!=revision||probingNode!=node)return;
   probingNode=null;
   node.Set(ms);
   if(manual&&ms>=0)ShowRefreshNotice("Пинг обновлён");
   last.Text=PingMode+"   ·   "+node.PingText+"   ·   "+DateTime.Now.ToString("HH:mm:ss");
   Details();
   if(prefs.Cards||!visibleOrderMatches())RenderRows();
   Log(ms<0?"Пинг выбранного сервера | нет ответа":"Пинг выбранного сервера | "+ms+" мс");
  });}catch(TaskCanceledException){}
 }
 static async Task Worker(Queue<IGrouping<string,Node>> queue,int stamp){
  while(revision==stamp&&queue.Count>0){
   var group=queue.Dequeue();
   var versions=group.ToDictionary(row=>row,row=>row.ManualVersion);
   int ms=await MeasureNode(group.First());
   if(stamp!=revision)return;
   foreach(var row in group)if(row!=probingNode&&row.ManualVersion==versions[row])row.Set(ms);
  }
 }
 static async void Measure(bool manual=false){
  if(refreshing||all.Count==0||testing||stopping||DirectPing&&session.status!=1)return;
  if(!manual&&(!prefs.AutoPing||prefs.PauseHidden&&!win.IsVisible))return;
  int stamp=revision;
  if(manual)HideRefreshNotice();
  refreshing=true;probe.IsEnabled=false;
  last.Text="Измеряем задержку…   ·   "+PingMode;
  try{
   var q=new Queue<IGrouping<string,Node>>(all.GroupBy(x=>DirectPing?x.Host+"|"+x.Port+"|"+(x.Index==Math.Max(0,selected)):x.Host,StringComparer.OrdinalIgnoreCase));
   var workers=Enumerable.Range(0,Math.Min(28,q.Count)).Select(i=>Worker(q,stamp)).ToArray();
   await Task.WhenAll(workers);
   if(stamp!=revision)return;
   Details();
   if(prefs.Cards||!visibleOrderMatches())RenderRows();
   last.Text=PingMode+"   ·   Обновлено в "+DateTime.Now.ToString("HH:mm:ss")+(prefs.AutoPing?"   ·   Каждую минуту":"");
   int replies=all.Count(x=>x.Delay>=0);
   if(manual&&replies>0)ShowRefreshNotice("Пинг обновлён");
   Log("Пинг | ответили "+replies+" из "+all.Count);
  }catch(Exception e){Failure("Измерение пинга",e);if(stamp==revision)last.Text="Не удалось обновить пинг";}
  finally{if(stamp==revision){refreshing=false;probe.IsEnabled=true;}}
 }
 static int PingOrder(Node node){
  return node.Delay<0?int.MaxValue:(descending?-node.Delay:node.Delay);
 }
 static bool visibleOrderMatches(){
  int previous=int.MinValue;
  foreach(Node node in rows.Items){
   int ms=PingOrder(node);
   if(ms<previous)return false;
   previous=ms;
  }
  return true;
 }
 static void TestTimer(){
  HideRefreshNotice();
  secret.Password="vless://11111111-2222-4444-8888-555555555555@127.0.0.1:443?security=tls";
  Require(all.Count==1&&all[0].Host=="127.0.0.1","direct profile");
  var frame=new DispatcherFrame();
  var watchdog=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(20)};
  var start=DateTime.UtcNow;
  testing=false;
  minute.Interval=TimeSpan.FromMilliseconds(80);
  watchdog.Tick+=(s,e)=>{if(all[0].Delay>=0||DateTime.UtcNow-start>TimeSpan.FromSeconds(4))frame.Continue=false;};
  watchdog.Start();minute.Start();Dispatcher.PushFrame(frame);
  minute.Stop();watchdog.Stop();minute.Interval=TimeSpan.FromMinutes(1);testing=true;
  Require(all[0].Delay>=0&&last.Text.Contains("Обновлено"),"timer + UI");
  Require(!noticeTimer.IsEnabled,"silent automatic ping");
  testing=false;
  try{
   probe.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
   WaitUi(()=>!refreshing&&noticeTimer.IsEnabled);
   Require(Find<TextBlock>("RefreshNoticeText").Text=="Пинг обновлён","manual list ping notice");
  }finally{testing=true;minute.Stop();HideRefreshNotice();}
 }
 static void Sample(){
  string root="vless://11111111-2222-4444-8888-555555555555@";
  string[] names={"Финляндия · Хельсинки","Германия · Франкфурт","Нидерланды · Амстердам","Швеция · Стокгольм","Польша · Варшава","США · Нью-Йорк","Япония · Токио"};
  string[] cities={"hel","fra","ams","sto","waw","nyc","tyo"};
  int[] ms={42,68,85,54,104,181,231};
  secret.Password="https://example.org/demo";savedUrl=secret.Password;
  links=names.Select((name,i)=>root+cities[i]+".example.org:443?security=tls&type="+(i%2==0?"xhttp":"tcp")+"#"+Uri.EscapeDataString(name)).ToList();
  Populate(1);
  for(int j=0;j<all.Count;j++)all[j].Set(ms[j]);
  RenderRows();
  Require(rows.Items.Cast<Node>().Select(n=>n.Delay).SequenceEqual(ms.OrderBy(x=>x))&&((Node)rows.SelectedItem).Index==1,"ascending");
  sort.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(rows.Items.Cast<Node>().Select(n=>n.Delay).SequenceEqual(ms.OrderByDescending(x=>x))&&visibleOrderMatches(),"descending");
  all[6].Set(-1);Require(!visibleOrderMatches(),"ping changed");RenderRows();
  Require(((Node)rows.Items[6]).Delay==-1&&((Node)rows.SelectedItem).Index==1,"offline last descending");
  sort.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(((Node)rows.Items[6]).Delay==-1&&visibleOrderMatches(),"offline last ascending");
  all[6].Set(ms[6]);
  search.Text="Токио";Require(rows.Items.Count==1&&selected==1,"search");
  search.Clear();RenderRows();
  Require(minute.Interval==TimeSpan.FromMinutes(1),"timer");
  int echo=Task.Run(()=>Echo("127.0.0.1")).Result;
  Require(echo>=0,"loopback ping");
  Details();
  last.Text="Пример списка   ·   Тестовые значения пинга";
 }
}

