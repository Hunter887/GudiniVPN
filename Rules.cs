using System;
using System.IO;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using Microsoft.Win32;

partial class Gudini {
 public sealed class RouteBook {
  public int current;
  public List<RouteProfile> profiles=new List<RouteProfile>{new RouteProfile()};
 }
 public sealed class RouteProfile {
  public string name="Основной";
  public bool custom,directDefault,ruVpn=true;
  public List<RouteRule> entries=new List<RouteRule>();
 }
 public sealed class RouteRule {public string kind,target,action;}
 static RouteProfile ActiveRoute {get{return prefs.Routing.profiles[prefs.Routing.current];}}
 static readonly Dictionary<string,string> bundles=new Dictionary<string,string>{
  {"Telegram","telegram.org telegram.me t.me telegram.dog telegra.ph tdesktop.com telegram-cdn.org"},
  {"YouTube","youtube.com youtu.be youtube-nocookie.com ytimg.com googlevideo.com youtubei.googleapis.com youtube.googleapis.com ggpht.com"},
  {"Netflix","netflix.com netflix.net nflxvideo.net nflximg.net nflximg.com nflxso.net nflxext.com"},
  {"Discord","discord.com discordapp.com discordapp.net discord.gg discord.media discordcdn.com discordstatus.com"},
  {"OpenAI","openai.com chatgpt.com oaistatic.com oaiusercontent.com chat.com"},
  {"TikTok","tiktok.com tiktokv.com tiktokcdn.com tiktokcdn-us.com tiktokv.us musical.ly byteoversea.com"}
 };
 static readonly string[] ruleKinds={"app","domain","set"};
 static readonly string[] ruleActions={"vpn","direct","block"};
 static readonly string[] actionNames={"VPN","Напрямую","Блокировать"};
 static string RouteDomain(string value){
  string d=value.Trim().TrimEnd('.');
  if(d.StartsWith("*."))d=d.Substring(2);
  d=new System.Globalization.IdnMapping{UseStd3AsciiRules=true}.GetAscii(d).ToLowerInvariant();
  if(!d.Contains(".")||Uri.CheckHostName(d)!=UriHostNameType.Dns)throw new FormatException();
  return d;
 }
 static void ValidateRoute(RouteProfile p){
  if(p==null||String.IsNullOrWhiteSpace(p.name)||p.name.Length>36||p.name.Any(Char.IsControl)||p.entries==null||p.entries.Count>256)throw new FormatException();
  var seen=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
  foreach(var r in p.entries){
   if(r==null||!ruleActions.Contains(r.action)||!ruleKinds.Contains(r.kind)||String.IsNullOrWhiteSpace(r.target)||r.target.Length>512||r.target.Any(Char.IsControl))throw new FormatException();
   if(r.kind=="domain")r.target=RouteDomain(r.target);
   if(r.kind=="set"&&!bundles.ContainsKey(r.target))throw new FormatException();
   if(r.kind=="app"&&(!System.Text.RegularExpressions.Regex.IsMatch(r.target,@"^[a-zA-Z]:\\.+\.exe$",System.Text.RegularExpressions.RegexOptions.IgnoreCase)||Path.GetFullPath(r.target)!=r.target))throw new FormatException();
   if(!seen.Add(r.kind+"|"+r.target))throw new FormatException();
  }
 }
 static void NormalizeRoutes(Preferences s){
  var book=s.Routing??(s.Routing=new RouteBook());
  if(book.profiles==null||book.current<0||book.current>=book.profiles.Count||book.profiles.Count>16)throw new FormatException();
  if(s.Rules!=null&&s.Rules.Count>0){
   var p=book.profiles[book.current];p.custom=true;
   foreach(var old in s.Rules)p.entries.Add(new RouteRule{kind="app",target=old.path,action=old.block?"block":"direct"});
  }
  s.Rules=null;
  foreach(var p in book.profiles)ValidateRoute(p);
 }
 static void AddAccessRules(List<object> rules,List<object> outputs){
  var p=ActiveRoute;
  if(!Net.Tun||!p.custom)return;
  // Gudini's health checks must test the tunnel even with direct routing by default.
  rules.Add(new {inbound="tun",process_path=new[]{System.Reflection.Assembly.GetExecutingAssembly().Location},domain=new[]{"www.gstatic.com","cp.cloudflare.com"},action="route",outbound="vpn"});
  bool bypass=false;
  Action<string,string,string[]> add=(action,field,values)=>{
   bool reject=action=="block"||action=="direct"&&Net.Kill;
   var rule=new Dictionary<string,object>{{"inbound","tun"},{"action",reject?"reject":"route"}};
   if(field!=null)rule[field]=values;
   if(!reject){
    rule["outbound"]=action=="direct"?"bypass":"vpn";
    if(action=="direct")bypass=true;
   }
   rules.Add(rule);
  };
  foreach(string kind in ruleKinds)
   foreach(var r in p.entries.Where(x=>x.kind==kind))
    add(r.action,kind=="app"?"process_path":"domain_suffix",kind=="set"?bundles[r.target].Split(' '):new[]{r.target});
  if(p.ruVpn==p.directDefault)add(p.ruVpn?"vpn":"direct","domain_suffix",new[]{"ru","xn--p1ai","su"});
  if(p.directDefault)add("direct",null,null);
  if(bypass)outputs.Add(new {type="direct",tag="bypass"});
 }

 static bool RoutingVisible {get{return Find<Grid>("Routing").Visibility==Visibility.Visible;}}
 static string routePage,routeMessage;
 static StackPanel RouteBody {get{return Find<StackPanel>("RouteBody");}}
 static void InitRouting(){
  try{NormalizeRoutes(prefs);}
  catch(Exception ex){Failure("Чтение правил",ex);prefs.Routing=new RouteBook();prefs.Rules=null;info.Text="Ошибка чтения правил. Выбран режим «Весь ПК».";}
  Find<Button>("RulesButton").Click+=(s,e)=>OpenRouting("main");
  Find<Button>("RouteReturn").Click+=(s,e)=>LeaveRuleEditor();
 }
 static void CloseRouting(){
  if(!RoutingVisible)return;
  Find<Grid>("Routing").Visibility=Visibility.Collapsed;
  Find<Button>("RulesButton").Visibility=Visibility.Visible;
  info.Text=routeMessage;
 }
 static void LeaveRuleEditor(){if(routePage=="main")SetScreen(false);else OpenRouting("main");}
 static void OpenRouting(string page,bool keep=false){
  if(!RoutingVisible){
   if(busy)return;
   SetScreen(false);routeMessage=info.Text;
   Find<Grid>("Dashboard").Visibility=Visibility.Collapsed;
   Find<Button>("RulesButton").Visibility=Visibility.Collapsed;
   Grid.SetColumn(Find<Button>("Back"),0);
   Find<Button>("Back").Visibility=Visibility.Visible;
   Find<Grid>("Routing").Visibility=Visibility.Visible;AnimateSky();
  }
  routePage=page;
  var scroll=Find<ScrollViewer>("RouteScroll");
  double offset=keep?scroll.VerticalOffset:0;
  RouteBody.Children.Clear();
  Find<Button>("RouteReturn").Visibility=page=="main"?Visibility.Collapsed:Visibility.Visible;
  Find<TextBlock>("RouteTitle").Text=page=="main"?"Маршрутизация":page=="apps"?"Приложения":page=="sets"?"Готовые правила":page=="add"?"Добавить правило":page=="edit"?"Изменить профиль":"Создать профиль";
  Find<TextBlock>("RouteSubtitle").Text=!Net.Tun?"Для работы правил включите TUN в настройках сети.":"Изменения применятся при следующем подключении TUN.";
  info.Text=Net.Kill?"Kill Switch блокирует все прямые подключения.":"Приоритет правил от высшего к низшему — приложение, домен, набор, российские сайты, остальной трафик.";
  if(page=="main")RouteMain();
  else if(page=="apps")RouteApps();
  else if(page=="sets")RouteSets();
  else RouteEditor(page);
  scroll.ScrollToVerticalOffset(offset);
 }
 static void CommitRoute(string page="main"){
  OpenRouting(page,routePage==page);SaveSettings();
 }
 static Button RButton(string label,Action click,bool primary=false){
  var b=new Button{Content=label,Height=35,Margin=new Thickness(7,0,0,0),Padding=new Thickness(14,0,14,0)};
  if(primary){b.Background=(Brush)win.FindResource("Accent");b.Foreground=new SolidColorBrush(Raw("#211437"));}
  b.Click+=(s,e)=>click();return b;
 }
 static DockPanel RLine(string title,UIElement right){
  var line=new DockPanel{Margin=new Thickness(0,5,0,10)};
  DockPanel.SetDock(right,Dock.Right);line.Children.Add(right);
  line.Children.Add(CardText(title,18,"#F6F4FF",FontWeights.Bold));
  RouteBody.Children.Add(line);return line;
 }
 static Border RCard(string icon,string title,string hint,UIElement right,bool active=false){
  var row=new DockPanel();
  var symbol=Glyph(icon,19);symbol.Foreground=ColorOf("#CBB6FF");
  var tile=new Border{Width=39,Height=39,CornerRadius=new CornerRadius(12),Background=ColorOf("#30234D"),Child=symbol,Margin=new Thickness(0,0,13,0)};
  if(icon=="RU"){tile.Child=null;tile.Background=FlagFor("RU");tile.Height=27;tile.CornerRadius=new CornerRadius(6);}
  row.Children.Add(tile);
  if(right!=null){DockPanel.SetDock(right,Dock.Right);row.Children.Add(right);}
  var lines=new StackPanel{VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(0,0,6,0)};
  lines.Children.Add(CardText(title,15,"#F6F4FF",FontWeights.SemiBold));
  var desc=CardText(hint,13,"#B0ABBE",FontWeights.Normal);desc.Margin=new Thickness(0,3,0,0);lines.Children.Add(desc);
  row.Children.Add(lines);
  return new Border{Child=row,Padding=new Thickness(16,12,16,12),CornerRadius=new CornerRadius(16),Margin=new Thickness(0,0,0,10),Background=ColorOf(active?"#30234D":"#191726"),BorderThickness=new Thickness(active?2:1),BorderBrush=ColorOf(active?"#B69BFF":"#38304C")};
 }
 static void RouteMain(){
  var p=ActiveRoute;var book=prefs.Routing;
  var modes=new UniformGrid{Columns=2,Rows=1,Margin=new Thickness(0,0,0,4)};
  foreach(bool custom in new[]{false,true}){
   bool chosen=custom==p.custom;
   var mark=Glyph(chosen?"\uE930":"\uEA3A",18);mark.Foreground=ColorOf(chosen?"#CBB6FF":"#A49DBB");
   var card=RCard(custom?"\uE9E9":"\uE7F4",custom?"По приложениям":"Весь ПК",custom?"Свои маршруты для программ и сайтов":"Весь трафик через VPN",mark,chosen);
   var b=FlatButton(card,custom?"По приложениям":"Весь ПК");
   b.Margin=new Thickness(custom?6:0,0,custom?0:6,0);
   b.Click+=(s,e)=>{p.custom=custom;CommitRoute();};modes.Children.Add(b);
  }
  RouteBody.Children.Add(modes);
  RouteBody.Children.Add(RCard("\uE71D","Приложения","Выберите программы для VPN, прямого доступа или блокировки",RButton("Открыть",()=>OpenRouting("apps"),true)));
  RouteBody.Children.Add(RCard("\uE945","Готовые правила","Telegram, YouTube, Netflix, Discord, OpenAI и TikTok",RButton("Добавить набор",()=>OpenRouting("sets"),true)));
  var tools=Horizontal();
  tools.Children.Add(RButton("↓  Импорт",()=>RouteTransfer(true)));
  tools.Children.Add(RButton("↑  Экспорт",()=>RouteTransfer(false)));
  tools.Children.Add(RButton("＋  Добавить",()=>OpenRouting("add"),true));
  RLine("Мои правила   ·   "+p.entries.Count,tools);
  var profiles=new WrapPanel{Margin=new Thickness(-7,0,0,7)};
  foreach(var item in book.profiles){
   var b=RButton(item.name+"   "+item.entries.Count,()=>{book.current=book.profiles.IndexOf(item);CommitRoute();},item==p);
   b.Margin=new Thickness(7,0,0,6);profiles.Children.Add(b);
   if(item==p){var more=RButton("•••",()=>OpenRouting("edit"));more.ToolTip="Изменить профиль";more.Margin=b.Margin;profiles.Children.Add(more);}
  }
  profiles.Children.Add(RButton("＋  Создать профиль",()=>OpenRouting("create")));
  RouteBody.Children.Add(profiles);
  RouteSwitch("RU","Российские сайты","Домены .ru, .рф и .su и их поддомены",p.ruVpn,x=>p.ruVpn=x);
  RouteSwitch("\uE774","Остальной трафик","Маршрут для всего, что не попало под правила",!p.directDefault,x=>p.directDefault=!x);
  if(!p.custom)RouteBody.Children.Add(CardText("В режиме «Весь ПК» исключения не действуют. Изменение правил включит режим «По приложениям».",13,"#BBA4EE",FontWeights.Normal));
  foreach(var r in p.entries.OrderBy(x=>Array.IndexOf(ruleKinds,x.kind)))RouteRow(r);
 }
 static void RouteSwitch(string icon,string title,string hint,bool vpn,Action<bool> change){
  var line=Horizontal();
  line.Children.Add(CardText(vpn?"Через VPN":"Без VPN",13,"#CBB6FF",FontWeights.SemiBold));
  var toggle=new CheckBox{Style=(Style)win.FindResource("Option"),IsChecked=vpn,Margin=new Thickness(12,0,0,0),VerticalAlignment=VerticalAlignment.Center};
  toggle.Click+=(s,e)=>{change(toggle.IsChecked==true);ActiveRoute.custom=true;CommitRoute();};
  line.Children.Add(toggle);RouteBody.Children.Add(RCard(icon,title,hint,line));
 }
 static void RouteRow(RouteRule r){
  var tools=Horizontal();
  for(int i=0;i<ruleActions.Length;i++){
   string a=ruleActions[i];
   tools.Children.Add(RButton(actionNames[i],()=>{r.action=a;ActiveRoute.custom=true;CommitRoute(routePage);},r.action==a));
  }
  var del=RButton("×",()=>{ActiveRoute.entries.Remove(r);CommitRoute(routePage);});del.ToolTip="Удалить правило";tools.Children.Add(del);
  bool app=r.kind=="app";
  var card=RCard(app?"\uE71D":r.kind=="set"?"\uE945":"\uE774",app?Path.GetFileName(r.target):r.target,app?r.target:r.kind=="set"?"Набор доменов":"Домен и все поддомены",tools);
  card.ToolTip=r.kind=="set"?bundles[r.target]:r.target;RouteBody.Children.Add(card);
 }
 static void RouteApps(){
  RLine("Программы  ·  "+ActiveRoute.name,RButton("＋  Выбрать EXE",PickApps,true));
  RouteBody.Children.Add(RCard("\uE946","Маршрут для программы","Добавьте EXE-файлы, затем выберите маршрут для каждого. Изначально выбран VPN.",null));
  foreach(var r in ActiveRoute.entries.Where(x=>x.kind=="app"))RouteRow(r);
 }
 static void PickApps(){
  var dialog=new OpenFileDialog{Filter="Приложения (*.exe)|*.exe",Multiselect=true};
  if(dialog.ShowDialog(win)!=true)return;
  var p=ActiveRoute;
  try{
   var additions=dialog.FileNames.Distinct(StringComparer.OrdinalIgnoreCase).Where(path=>!p.entries.Any(r=>r.kind=="app"&&String.Equals(path,r.target,StringComparison.OrdinalIgnoreCase))).Select(path=>new RouteRule{kind="app",target=path,action="vpn"}).ToList();
   ValidateRoute(new RouteProfile{entries=p.entries.Concat(additions).ToList()});
   p.entries.AddRange(additions);p.custom=true;CommitRoute("apps");
  }catch(Exception){info.Text="Выберите локальные EXE-файлы. В профиле может быть до 256 правил.";}
 }
 static void RouteSets(){
  RLine("Наборы доменов  ·  "+ActiveRoute.name,new Border());
  foreach(var item in bundles){
   var found=ActiveRoute.entries.FirstOrDefault(r=>r.kind=="set"&&r.target==item.Key);
   if(found!=null){RouteRow(found);continue;}
   var card=RCard("\uE945",item.Key,item.Value.Replace(" ",", "),RButton("＋  Через VPN",()=>AddRoute("set",item.Key,"vpn","sets"),true));
   card.ToolTip=item.Value;RouteBody.Children.Add(card);
  }
 }
 static void AddRoute(string kind,string target,string action,string page){
  var p=ActiveRoute;
  if(p.entries.Count>=256){info.Text="В профиле может быть до 256 правил.";return;}
  if(p.entries.Any(x=>x.kind==kind&&x.target==target)){info.Text="Это правило уже есть в профиле.";return;}
  p.entries.Add(new RouteRule{kind=kind,target=target,action=action});p.custom=true;CommitRoute(page);
 }
 static void RouteEditor(string page){
  bool add=page=="add",edit=page=="edit";
  var book=prefs.Routing;
  var box=new TextBox{Text=edit?ActiveRoute.name:"",Width=320,Height=38,MaxLength=add?253:36,VerticalContentAlignment=VerticalAlignment.Center,Background=ColorOf("#100E1D"),Foreground=ColorOf("#F6F4FF"),CaretBrush=ColorOf("#F6F4FF"),Padding=new Thickness(9,0,9,0),BorderBrush=ColorOf("#50426B")};
  RouteBody.Children.Add(RCard(add?"\uE774":"\uE8B7",add?"Домен сайта":"Название профиля",add?"Например, example.org. Включает поддомены.":"До 36 символов",box));
  var actions=Horizontal();actions.HorizontalAlignment=HorizontalAlignment.Right;
  if(add){
   for(int i=0;i<ruleActions.Length;i++){
    string a=ruleActions[i];
    actions.Children.Add(RButton(actionNames[i],()=>{
     string target;
     try{target=RouteDomain(box.Text);}catch(ArgumentException){info.Text="Введите домен без https:// и пути.";return;}catch(FormatException){info.Text="Введите домен без https:// и пути.";return;}
     AddRoute("domain",target,a,"main");
    },i==0));
   }
   RouteBody.Children.Add(actions);
   RouteBody.Children.Add(RCard("\uE71D","Правило для приложения","Маршрут по пути к EXE-файлу",RButton("Выбрать EXE",PickApps)));
  }else{
   if(edit&&book.profiles.Count>1){
    var delete=RButton("Удалить профиль",()=>{});
    delete.Click+=(s,e)=>{
     if((string)delete.Content=="Удалить профиль"){delete.Content="Подтвердить удаление";return;}
     book.profiles.RemoveAt(book.current);book.current=0;CommitRoute();
    };actions.Children.Add(delete);
   }
   actions.Children.Add(RButton("Сохранить",()=>{
    string name=box.Text.Trim();
    if(name==""||name.Any(Char.IsControl)||book.profiles.Any(x=>(!edit||x!=ActiveRoute)&&String.Equals(name,x.name,StringComparison.OrdinalIgnoreCase))){info.Text="Укажите уникальное имя профиля.";return;}
    if(edit)ActiveRoute.name=name;
    else if(!InsertRouteProfile(new RouteProfile{name=name,custom=true}))return;
    CommitRoute();
   },true));RouteBody.Children.Add(actions);
  }
  box.Focus();box.SelectAll();
 }
 static bool InsertRouteProfile(RouteProfile p){
  var book=prefs.Routing;
  if(book.profiles.Count>=16){info.Text="Можно создать до 16 профилей.";return false;}
  string name=p.name.Trim();p.name=name;int n=1;
  while(book.profiles.Any(x=>String.Equals(x.name,p.name,StringComparison.OrdinalIgnoreCase)))p.name=name.Substring(0,Math.Min(name.Length,31))+" ("+(++n)+")";
  book.profiles.Add(p);book.current=book.profiles.Count-1;return true;
 }
 static void RouteTransfer(bool import){
  try{
   if(import){
    var pick=new OpenFileDialog{Filter="Профиль Gudini (*.json)|*.json"};
    if(pick.ShowDialog(win)!=true)return;
    if(new FileInfo(pick.FileName).Length>1048576)throw new FormatException();
    string source=File.ReadAllText(pick.FileName);
    var fields=json.Deserialize<Dictionary<string,object>>(source);
    if(!new[]{"name","entries","custom","directDefault","ruVpn"}.All(fields.ContainsKey))throw new FormatException();
    var p=json.Deserialize<RouteProfile>(source);ValidateRoute(p);
    if(InsertRouteProfile(p))CommitRoute();
   }else{
    var save=new SaveFileDialog{Filter="Профиль Gudini (*.json)|*.json",FileName="Gudini-rules.json"};
    if(save.ShowDialog(win)==true){File.WriteAllText(save.FileName,json.Serialize(ActiveRoute));info.Text="Профиль экспортирован.";}
   }
  }catch(Exception ex){Failure("Профиль правил",ex);info.Text=import?"Не удалось прочитать профиль правил Gudini.":"Не удалось сохранить профиль.";}
 }
 static void TestRouting(){
  var old=prefs.Routing;bool tun=Net.Tun,kill=Net.Kill;
  try{
   var s=new Preferences{Rules=new List<AppRule>{new AppRule{path=@"C:\Test\Browser.exe",block=true}}};
   NormalizeRoutes(s);NormalizeRoutes(s);
   Require(s.Routing.profiles[0].custom&&s.Routing.profiles[0].entries.Count==1,"migration");
   prefs.Routing=new RouteBook();Net.Tun=true;Net.Kill=false;
   SetScreen(false);win.UpdateLayout();
   var nav=new[]{"RulesButton","Subscriptions","Settings","Journal"};
   Func<string,Point> position=name=>Find<Button>(name).TranslatePoint(new Point(),win);
   var origins=nav.Select(position).ToArray();
   foreach(int index in new[]{1,2,0}){
    Find<Button>(nav[index]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));win.UpdateLayout();
    for(int k=0;k<nav.Length;k++){
     string slot=k==index?"Back":nav[k];
     Require(Find<Button>(slot).IsVisible&&position(slot)==origins[k],"fixed navigation "+slot);
    }
    Find<Button>("Back").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));win.UpdateLayout();
   }
   Find<Button>("RulesButton").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));win.UpdateLayout();
   Require(RoutingVisible&&Find<Button>("Back").IsVisible,"routing navigation");
   ((Button)((UniformGrid)RouteBody.Children[0]).Children[1]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
   Require(ActiveRoute.custom,"custom routes");
   win.UpdateLayout();RenderExample("rules.png");
   OpenRouting("apps");OpenRouting("sets");
   foreach(var bundle in bundles.Keys)AddRoute("set",bundle,"vpn","sets");
   OpenRouting("add");AddRoute("domain",RouteDomain("*.пример.рф"),"block","main");
   ActiveRoute.directDefault=true;
   var cfg=Parse("vless://11111111-2222-4444-8888-555555555555@example.org:443?security=tls&type=tcp",System.Net.IPAddress.Parse("192.0.2.1"));
   File.WriteAllText("routing-test.json",cfg);
   Require(cfg.Contains("xn--e1afmkfd")&&cfg.Contains("googlevideo.com")&&cfg.Contains("bypass"),"domain rules");
   using(var check=Launch("check",cfg)){check.WaitForExit();Require(check.ExitCode==0,"domain config");}
   var p=json.Deserialize<RouteProfile>(json.Serialize(ActiveRoute));ValidateRoute(p);
   Require(InsertRouteProfile(p)&&p.name!="Основной"&&p.entries.Count==7,"profile import");
   p.custom=false;var rules=new List<object>();AddAccessRules(rules,new List<object>());Require(rules.Count==0,"whole pc");
   p.custom=true;p.directDefault=false;p.ruVpn=false;
   Net.Kill=true;
   AddAccessRules(rules,new List<object>());
   Require(!json.Serialize(rules).Contains("bypass")&&json.Serialize(rules.Last()).Contains("reject"),"kill switch domain protection");
   Net.Kill=false;rules.Clear();
   AddAccessRules(rules,new List<object>());Require(json.Serialize(rules).Contains("xn--p1ai"),"Russian sites");
   Net.Tun=false;rules.Clear();AddAccessRules(rules,new List<object>());Require(rules.Count==0,"proxy rules");
   OpenRouting("edit");LeaveRuleEditor();LeaveRuleEditor();
  }finally{prefs.Routing=old;Net.Tun=tun;Net.Kill=kill;}
 }
}
