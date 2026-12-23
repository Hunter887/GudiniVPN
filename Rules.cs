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
  public List<RouteProfile> profiles=new List<RouteProfile>();
  public RouteProfile defaults=new RouteProfile{name="Без профиля"};
  public RouteProfile Selected(){return profiles.Count==0||current==-1?defaults:profiles[current];}
 }
 public sealed class RouteProfile {
  public string name="Основной";
  public bool custom,directDefault,ruVpn=true;
  public List<RouteRule> entries=new List<RouteRule>();
 }
 public sealed class RouteRule {public string kind,target,action,title,server;}
 static RouteProfile ActiveRoute {get{return prefs.Routing.Selected();}}
 static readonly Dictionary<string,string> bundles=new Dictionary<string,string>{
  {"Telegram","telegram.org telegram.me t.me telegram.dog telegra.ph tdesktop.com telegram-cdn.org"},
  {"YouTube","youtube.com youtu.be youtube-nocookie.com ytimg.com googlevideo.com youtubei.googleapis.com youtube.googleapis.com ggpht.com"},
  {"Netflix","netflix.com netflix.net nflxvideo.net nflximg.net nflximg.com nflxso.net nflxext.com"},
  {"Discord","discord.com discordapp.com discordapp.net discord.gg discord.media discordcdn.com discordstatus.com"},
  {"OpenAI","openai.com chatgpt.com oaistatic.com oaiusercontent.com chat.com"},
  {"TikTok","tiktok.com tiktokv.com tiktokcdn.com tiktokcdn-us.com tiktokv.us musical.ly byteoversea.com"}
 };
 static readonly string[] ruleKinds={"app","process","domain","keyword","set","geosite","cidr","geoip"};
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
   NormalizeRule(r);
   if(r.kind=="set"&&!bundles.ContainsKey(r.target))throw new FormatException();
   if(r.kind=="app"&&(!System.Text.RegularExpressions.Regex.IsMatch(r.target,@"^[a-zA-Z]:\\.+\.exe$",System.Text.RegularExpressions.RegexOptions.IgnoreCase)||Path.GetFullPath(r.target)!=r.target))throw new FormatException();
   if(!seen.Add(r.kind+"|"+r.target))throw new FormatException();
  }
 }
 static void NormalizeRoutes(Preferences s){
  var book=s.Routing??(s.Routing=new RouteBook());
  if(book.profiles==null||book.profiles.Count>16||book.current< -1||book.current>=Math.Max(1,book.profiles.Count))throw new FormatException();
  if(book.profiles.Count==0)book.current=0;
  ValidateRoute(book.defaults);
  if(s.Rules!=null&&s.Rules.Count>0){
   var p=book.Selected();p.custom=true;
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
  Action<string,string,string[],string> add=(action,field,values,tag)=>{
   bool reject=action=="block"||action=="direct"&&Net.Kill;
   var rule=new Dictionary<string,object>{{"inbound","tun"},{"action",reject?"reject":"route"}};
   if(field!=null)rule[field]=values;
   if(!reject){
    rule["outbound"]=action=="direct"?"bypass":tag;
    if(action=="direct")bypass=true;
   }
   rules.Add(rule);
  };
  foreach(string kind in ruleKinds)
   foreach(var r in p.entries.Where(x=>x.kind==kind))
    add(r.action,RuleField(kind),kind=="set"?bundles[r.target].Split(' '):new[]{Geo(r)?GeoTag(r):r.target},RouteTag(r));
  if(p.ruVpn==p.directDefault)add(p.ruVpn?"vpn":"direct","domain_suffix",new[]{"ru","xn--p1ai","su"},"vpn");
  if(p.directDefault)add("direct",null,null,"vpn");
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
  filterOwner=null;ruleFilter="";info.Text=routeMessage;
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
  if(page=="add"){
   if(ruleDialog==null){ruleDialog=new RuleDialog();ruleDialog.Open();}
   return;
  }
  if(page=="apps"){
   if(appPicker!=null)return;
   OpenRouting("main",true);
   appPicker=new AppPicker();appPicker.Open();return;
  }
  routePage=page;
  var scroll=Find<ScrollViewer>("RouteScroll");
  var bar=typeof(ScrollBar);
  if(!scroll.Resources.Contains(bar))scroll.Resources[bar]=Find<ScrollViewer>("CardView").Resources[bar];
  double offset=keep?scroll.VerticalOffset:0;
  RouteBody.Children.Clear();
  Find<Button>("RouteReturn").Visibility=page=="main"?Visibility.Collapsed:Visibility.Visible;
  Find<TextBlock>("RouteTitle").Text=page=="main"?"Маршрутизация":page=="sets"?"Готовые правила":page=="edit"?"Изменить профиль":"Создать профиль";
  Find<TextBlock>("RouteSubtitle").Text=!Net.Tun?"Для работы правил включите TUN в настройках сети.":"Изменения применятся при следующем подключении TUN.";
  info.Text=Net.Kill?"Kill Switch блокирует все прямые подключения.":"";
  if(page=="main")RouteMain();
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
  var defaults=book.defaults;
  bool showDefaults=book.profiles.Count>0&&(p==defaults||defaults.entries.Count>0||defaults.directDefault||!defaults.ruVpn);
  for(int i=showDefaults?-1:0;i<book.profiles.Count;i++){
   int index=i; // The legacy Windows compiler shares foreach variables across closures.
   var item=index<0?defaults:book.profiles[index];
   var b=RButton(item.name+"   "+item.entries.Count,()=>{book.current=index;CommitRoute();},item==p);
   b.Margin=new Thickness(7,0,0,6);profiles.Children.Add(b);
   if(item==p&&index>=0){var more=RButton("•••",()=>OpenRouting("edit"));more.ToolTip="Изменить профиль";more.Margin=b.Margin;profiles.Children.Add(more);}
  }
  profiles.Children.Add(RButton("＋  Создать профиль",()=>OpenRouting("create")));
  RouteBody.Children.Add(profiles);
  RouteSwitch("RU","Российские сайты","Домены .ru, .рф и .su и их поддомены",p.ruVpn,x=>p.ruVpn=x);
  RouteSwitch("\uE774","Остальной трафик","Маршрут для всего, что не попало под правила",!p.directDefault,x=>p.directDefault=!x);
  if(!p.custom)RouteBody.Children.Add(CardText("В режиме «Весь ПК» исключения не действуют. Изменение правил включит режим «По приложениям».",13,"#BBA4EE",FontWeights.Normal));
  RouteList(p);
 }
 static void RouteSwitch(string icon,string title,string hint,bool vpn,Action<bool> change){
  var line=Horizontal();
  line.Children.Add(CardText(vpn?"Через VPN":"Без VPN",13,"#CBB6FF",FontWeights.SemiBold));
  var toggle=new CheckBox{Style=(Style)win.FindResource("Option"),IsChecked=vpn,Margin=new Thickness(12,0,0,0),VerticalAlignment=VerticalAlignment.Center};
  toggle.Click+=(s,e)=>{change(toggle.IsChecked==true);ActiveRoute.custom=true;CommitRoute();};
  line.Children.Add(toggle);RouteBody.Children.Add(RCard(icon,title,hint,line));
 }
 static string ruleFilter="";
 static RouteProfile filterOwner;
 static Button RuleIcon(string glyph,string hint,Action click){
  var icon=Glyph(glyph,16);icon.Foreground=ColorOf("#B8AFD4");
  var b=FlatButton(icon,hint);b.Width=34;b.Height=36;
  b.MouseEnter+=(s,e)=>icon.Foreground=ColorOf(glyph=="\uE74D"?"#FF998F":"#F6F4FF");
  b.MouseLeave+=(s,e)=>icon.Foreground=ColorOf("#B8AFD4");
  b.Click+=(s,e)=>click();return b;
 }
 static string RuleDescription(RouteRule r){
  switch(r.kind){
   case "domain":return "Сайт "+r.target+" и его поддомены";
   case "app":case "process":return "Программа "+Path.GetFileName(r.target);
   case "set":return "Набор доменов · "+r.target;
   default:return RuleCaption(r.kind)+" · "+r.target;
  }
 }
 static void RouteList(RouteProfile p){
  if(filterOwner!=p){filterOwner=p;ruleFilter="";}
  if(p.entries.Count==0){ruleFilter="";return;}
  var field=new DockPanel();
  var lens=Glyph("\uE721",15);lens.Margin=new Thickness(14,0,10,0);lens.Foreground=ColorOf("#B8AFD4");field.Children.Add(lens);
  var query=new TextBox{Text=ruleFilter,Height=41,Background=Brushes.Transparent,BorderThickness=new Thickness(0),VerticalContentAlignment=VerticalAlignment.Center,Foreground=ColorOf("#F6F4FF"),CaretBrush=ColorOf("#F6F4FF"),FontSize=14};
  System.Windows.Automation.AutomationProperties.SetName(query,"Поиск по правилам");
  var clear=RuleIcon("\uE711","Очистить поиск",()=>{query.Clear();query.Focus();});
  DockPanel.SetDock(clear,Dock.Right);field.Children.Add(clear);
  var count=CardText("",12,"#B8AFD4",FontWeights.SemiBold);count.Margin=new Thickness(10,0,12,0);
  DockPanel.SetDock(count,Dock.Right);field.Children.Add(count);
  var prompt=CardText("Поиск по правилам",14,"#B8AFD4",FontWeights.Normal);prompt.IsHitTestVisible=false;
  var box=new Grid();box.Children.Add(query);box.Children.Add(prompt);field.Children.Add(box);
  var searchBar=new Border{Child=field,BorderBrush=ColorOf("#403657"),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(13),Background=ColorOf("#100E1D"),Margin=new Thickness(0,7,0,5)};
  RouteBody.Children.Add(searchBar);
  var list=new StackPanel();
  RouteBody.Children.Add(list);
  foreach(var r in p.entries.OrderBy(x=>Array.IndexOf(ruleKinds,x.kind)))list.Children.Add(RuleLine(r,list));
  var empty=CardText("Правила не найдены",14,"#B8AFD4",FontWeights.Normal);
  empty.HorizontalAlignment=HorizontalAlignment.Center;empty.Margin=new Thickness(0,25,0,20);RouteBody.Children.Add(empty);
  Action filter=()=>{
   ruleFilter=query.Text;
   string q=ruleFilter.Trim();int n=0;
   foreach(Border row in list.Children){
    bool match=((string)row.Tag).IndexOf(q,StringComparison.OrdinalIgnoreCase)>=0;
    row.Visibility=match?Visibility.Visible:Visibility.Collapsed;
    if(match)n++;
   }
   count.Text=q==""?n.ToString():n+" из "+list.Children.Count;
   empty.Visibility=n==0?Visibility.Visible:Visibility.Collapsed;
   prompt.Visibility=ruleFilter==""?Visibility.Visible:Visibility.Collapsed;
   clear.Visibility=ruleFilter==""?Visibility.Collapsed:Visibility.Visible;
  };
  query.TextChanged+=(s,e)=>filter();filter();
 }
 static Border RuleLine(RouteRule r,StackPanel list){
  bool app=r.kind=="app"||r.kind=="process",vpn=r.action=="vpn",blocked=r.action=="block";
  string title=String.IsNullOrEmpty(r.title)?(app?Path.GetFileNameWithoutExtension(r.target):r.target):r.title;
  string detail=RuleDescription(r);
  if(Bound(r))detail+="  ·  "+ServerCaption(r.server);
  if(Net.Kill&&r.action=="direct")detail+="  ·  Блокирует Kill Switch";
  string status=blocked?"Блокировка":vpn?"Через VPN":"Без VPN";
  var row=new DockPanel{Height=63,Margin=new Thickness(4,0,2,0)};
  string symbol=app?"\uE7F4":r.kind=="set"?"\uE945":r.kind=="geoip"?"\uE707":r.kind=="cidr"?"\uE8AB":"\uE774";
  var icon=Glyph(symbol,17);icon.Foreground=ColorOf(app?"#ABBFFF":"#CBB6FF");
  row.Children.Add(new Border{Child=icon,Width=38,Height=38,CornerRadius=new CornerRadius(19),Background=ColorOf(app?"#252137":"#30234D"),Margin=new Thickness(0,0,13,0)});
  var tools=Horizontal();
  var badge=CardText(status,12,blocked?"#FF998F":vpn?"#CFBBFF":"#F5C47E",FontWeights.Bold);
  tools.Children.Add(new Border{Child=badge,Background=ColorOf(vpn?"#30234D":"#252137"),CornerRadius=new CornerRadius(13),Padding=new Thickness(11,5,11,5),VerticalAlignment=VerticalAlignment.Center});
  Action edit=()=>{if(ruleDialog==null){ruleDialog=new RuleDialog();ruleDialog.Open(r);}};
  var toggle=new CheckBox{Style=(Style)win.FindResource("Option"),IsChecked=vpn,Margin=new Thickness(12,0,10,0),ToolTip=blocked?"Изменить блокировку":vpn?"Без VPN":"Через VPN"};
  System.Windows.Automation.AutomationProperties.SetName(toggle,title+" · "+status);
  toggle.Click+=(s,e)=>{
   if(blocked){toggle.IsChecked=false;edit();return;}
   r.action=toggle.IsChecked==true?"vpn":"direct";
   if(!ActiveRoute.custom||!String.IsNullOrWhiteSpace(ruleFilter)){
    ActiveRoute.custom=true;CommitRoute();return;
   }
   int index=list.Children.IndexOf((Border)row.Parent);
   list.Children.RemoveAt(index);list.Children.Insert(index,RuleLine(r,list));SaveSettings();
  };
  tools.Children.Add(toggle);
  tools.Children.Add(RuleIcon("\uE70F","Изменить правило",edit));
  var confirm=Horizontal();
  confirm.Visibility=Visibility.Collapsed;
  var right=new Grid();right.Children.Add(tools);right.Children.Add(confirm);
  DockPanel.SetDock(right,Dock.Right);row.Children.Add(right);
  tools.Children.Add(RuleIcon("\uE74D","Удалить правило",()=>{tools.Visibility=Visibility.Collapsed;confirm.Visibility=Visibility.Visible;}));
  confirm.Children.Add(RButton("Отмена",()=>{confirm.Visibility=Visibility.Collapsed;tools.Visibility=Visibility.Visible;}));
  var del=RButton("Удалить",()=>{ActiveRoute.entries.Remove(r);CommitRoute();});del.Foreground=ColorOf("#FF998F");confirm.Children.Add(del);
  var labels=new StackPanel{VerticalAlignment=VerticalAlignment.Center,ToolTip=r.kind=="set"?bundles[r.target]:r.target};
  labels.Children.Add(CardText(title,15,"#F6F4FF",FontWeights.Bold));
  labels.Children.Add(CardText(detail,13,"#B8AFD4",FontWeights.Normal));row.Children.Add(labels);
  return new Border{Child=row,BorderThickness=new Thickness(0,0,0,1),BorderBrush=ColorOf("#38304C"),Tag=String.Join(" ",title,detail,r.target,status,r.kind=="set"?bundles[r.target]:"")};
 }
 static void RouteRow(RouteRule r){
  var tools=Horizontal();
  for(int i=0;i<ruleActions.Length;i++){
   string a=ruleActions[i];
   tools.Children.Add(RButton(actionNames[i],()=>{r.action=a;ActiveRoute.custom=true;CommitRoute(routePage);},r.action==a));
  }
  var del=RButton("×",()=>{ActiveRoute.entries.Remove(r);CommitRoute(routePage);});del.ToolTip="Удалить правило";tools.Children.Add(del);
  bool app=r.kind=="app"||r.kind=="process";
  var caption=String.IsNullOrEmpty(r.title)?(app?Path.GetFileName(r.target):r.target):r.title;
  var hint=RuleCaption(r.kind)+(String.IsNullOrEmpty(r.title)?"":" · "+r.target);
  if(r.server!=null&&r.action=="vpn")hint+=" · "+ServerCaption(r.server);
  var card=RCard(app?"\uE71D":r.kind=="set"?"\uE945":"\uE774",caption,hint,tools);
  card.ToolTip=r.kind=="set"?bundles[r.target]:r.target;RouteBody.Children.Add(card);
 }
 static void PickApps(){
  var dialog=new OpenFileDialog{Filter="Приложения (*.exe)|*.exe",Multiselect=true};
  if(dialog.ShowDialog(win)!=true)return;
  var p=ActiveRoute;
  try{
   var additions=dialog.FileNames.Distinct(StringComparer.OrdinalIgnoreCase).Where(path=>!p.entries.Any(r=>r.kind=="app"&&String.Equals(path,r.target,StringComparison.OrdinalIgnoreCase))).Select(path=>new RouteRule{kind="app",target=path,action="vpn"}).ToList();
   ValidateRoute(new RouteProfile{entries=p.entries.Concat(additions).ToList()});
   p.entries.AddRange(additions);p.custom=true;
   if(appPicker==null)CommitRoute();else{SaveSettings();appPicker.MergeRules();}
  }catch(Exception){(appPicker==null?info:appPicker.Status).Text="Выберите локальные EXE-файлы. В профиле может быть до 256 правил.";}
 }
 static List<string> MissingSets(){
  return bundles.Keys.Except(ActiveRoute.entries.Where(r=>r.kind=="set").Select(r=>r.target)).ToList();
 }
 static void AddAllSets(){
  var p=ActiveRoute;
  var missing=MissingSets();
  if(missing.Count==0)return;
  if(p.entries.Count+missing.Count>256){
   info.Text="В профиле не хватает места для всех наборов. Лимит — 256 правил.";return;
  }
  p.entries.AddRange(missing.Select(key=>new RouteRule{kind="set",target=key,action="vpn"}));
  p.custom=true;CommitRoute("sets");
 }
 static void RouteSets(){
  int remaining=MissingSets().Count;
  var all=RButton(remaining==0?"Все наборы добавлены":remaining==bundles.Count?"＋  Добавить все через VPN":"＋  Добавить остальные через VPN",AddAllSets,remaining>0);
  all.IsEnabled=remaining>0;
  RLine("Наборы доменов  ·  "+ActiveRoute.name,all);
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
  bool edit=page=="edit";
  var book=prefs.Routing;
  var edited=edit?ActiveRoute:null;
  var box=new TextBox{Text=edit?edited.name:"",Width=320,Height=38,MaxLength=36,VerticalContentAlignment=VerticalAlignment.Center,Background=ColorOf("#100E1D"),Foreground=ColorOf("#F6F4FF"),CaretBrush=ColorOf("#F6F4FF"),Padding=new Thickness(9,0,9,0),BorderBrush=ColorOf("#50426B")};
  RouteBody.Children.Add(RCard("\uE8B7","Название профиля","До 36 символов",box));
  var actions=Horizontal();actions.HorizontalAlignment=HorizontalAlignment.Right;
   if(edit&&book.profiles.Contains(edited)){
    var delete=RButton("Удалить профиль",()=>{});
    delete.Click+=(s,e)=>{
     if((string)delete.Content=="Удалить профиль"){delete.Content="Подтвердить удаление";return;}
     int index=book.profiles.IndexOf(edited);
     if(index<0)return;
     book.profiles.RemoveAt(index);
     book.current=Math.Max(0,Math.Min(index,book.profiles.Count-1));CommitRoute();
    };actions.Children.Add(delete);
   }
   actions.Children.Add(RButton(edit?"Переименовать":"Создать профиль",()=>{
    string name=box.Text.Trim();
    if(name==""||name.Any(Char.IsControl)||book.profiles.Concat(new[]{book.defaults}).Any(x=>x!=edited&&String.Equals(name,x.name,StringComparison.OrdinalIgnoreCase))){info.Text="Укажите уникальное имя профиля.";return;}
    if(edit)edited.name=name;
    else if(!InsertRouteProfile(new RouteProfile{name=name,custom=true}))return;
    CommitRoute();
   },true));RouteBody.Children.Add(actions);
  box.Focus();box.SelectAll();
 }
 static bool InsertRouteProfile(RouteProfile p){
  var book=prefs.Routing;
  if(book.profiles.Count>=16){info.Text="Можно создать до 16 профилей.";return false;}
  string name=p.name.Trim();p.name=name;int n=1;
  while(book.profiles.Concat(new[]{book.defaults}).Any(x=>String.Equals(x.name,p.name,StringComparison.OrdinalIgnoreCase)))p.name=name.Substring(0,Math.Min(name.Length,31))+" ("+(++n)+")";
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
 static void TestRuleList(){
  var p=ActiveRoute;
  var pin=FavoriteKey(new Uri("vless://11111111-2222-4444-8888-555555555555@192.0.2.1:443"));
  p.entries.Add(new RouteRule{kind="process",target="Telegram.exe",action="vpn",server=pin});
  p.entries.Add(new RouteRule{kind="app",target=@"C:\Apps\Firefox.exe",action="direct"});
  p.entries.Add(new RouteRule{kind="process",target="Steam.exe",action="direct"});
  p.entries.Add(new RouteRule{kind="domain",target="wink.ru",action="direct"});
  p.entries.Add(new RouteRule{kind="domain",target="dedik.io",action="vpn"});
  p.entries.Add(new RouteRule{kind="domain",target="example.org",action="block"});
  p.entries.Add(new RouteRule{kind="set",target="YouTube",action="vpn"});
  p.entries.Add(new RouteRule{kind="geoip",target="de",action="vpn"});
  p.entries.Add(new RouteRule{kind="cidr",target="192.0.2.0/24",action="direct"});
  OpenRouting("main");win.UpdateLayout();
  Func<StackPanel> list=()=>RouteBody.Children.OfType<StackPanel>().Last();
  Func<TextBox> query=()=>((Grid)((DockPanel)((Border)RouteBody.Children[RouteBody.Children.Count-3]).Child).Children[3]).Children.OfType<TextBox>().Single();
  Func<Grid> right=()=>((DockPanel)list().Children.OfType<Border>().Single(x=>x.Visibility==Visibility.Visible).Child).Children.OfType<Grid>().Single();
  Func<StackPanel> tools=()=>((StackPanel)right().Children[0]);
  Action<Button> click=b=>b.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  query().Text="googlevideo";Require(tools()!=null,"search within set");
  click(tools().Children.OfType<Button>().First());ruleDialog.TestEdit("Видео");
  Require(p.entries[6].kind=="set"&&p.entries[6].title=="Видео","set rename");
  query().Text="TELEGRAM.EXE";
  var toggle=tools().Children.OfType<CheckBox>().Single();toggle.IsChecked=false;
  toggle.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(p.entries[0].action=="direct"&&query().Text=="TELEGRAM.EXE","toggle filtered rule");
  click(tools().Children.OfType<Button>().First());win.UpdateLayout();RenderExample("edit-rule.png");
  ruleDialog.TestEdit("Telegram Desktop");
  Require(p.entries[0].title=="Telegram Desktop"&&p.entries[0].server==pin&&p.entries.Count==9,"update in place");
  query().Clear();win.UpdateLayout();
  var scroll=Find<ScrollViewer>("RouteScroll");
  scroll.ScrollToVerticalOffset(RouteBody.Children[RouteBody.Children.Count-3].TranslatePoint(new Point(),RouteBody).Y);
  win.UpdateLayout();RenderExample("rule-list.png");
  double offset=scroll.VerticalOffset;
  var firstRow=(DockPanel)((Border)list().Children[0]).Child;
  var firstTools=(StackPanel)firstRow.Children.OfType<Grid>().Single().Children[0];
  var firstToggle=firstTools.Children.OfType<CheckBox>().Single();
  firstToggle.IsChecked=true;firstToggle.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(p.entries[1].action=="vpn","single row update");
  ruleDialog=new RuleDialog();ruleDialog.Open(p.entries[1]);ruleDialog.TestEdit("Firefox");
  win.UpdateLayout();Require(offset>0&&Math.Abs(offset-scroll.VerticalOffset)<1,"scroll after edit");
  query().Text="Telegram Desktop";
  click(tools().Children.OfType<Button>().Last());Require(p.entries.Count==9,"confirm delete");
  click(((StackPanel)right().Children[1]).Children.OfType<Button>().Last());
  Require(p.entries.Count==8&&p.entries.All(x=>x.target!="Telegram.exe"),"filtered deletion");
  p.entries.Clear();OpenRouting("main");
 }
 static void TestRouteProfiles(){
  Action<Button> click=b=>b.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Func<IEnumerable<Button>> tabs=()=>RouteBody.Children.OfType<WrapPanel>().Single().Children.OfType<Button>();
  Func<IEnumerable<Button>> actions=()=>((StackPanel)RouteBody.Children[1]).Children.OfType<Button>();
  Action<string> save=name=>{
   var field=((DockPanel)((Border)RouteBody.Children[0]).Child).Children.OfType<TextBox>().Single();
   field.Text=name;click(actions().Last());
  };
  Action remove=()=>{
   click(tabs().Single(b=>Equals(b.Content,"•••")));
   int count=prefs.Routing.profiles.Count;
   click(actions().First());Require(prefs.Routing.profiles.Count==count,"confirm profile deletion");
   click(actions().First());
  };
  Require(tabs().Count()==1,"no automatic profile");
  click(tabs().Last());LeaveRuleEditor();
  Require(prefs.Routing.profiles.Count==0,"cancel new profile");
  click(tabs().Last());save("1234");
  AddRoute("domain","example.org","vpn","main");
  click(tabs().Last());save("Работа");
  Require(ActiveRoute.name=="Работа"&&ActiveRoute.entries.Count==0&&prefs.Routing.profiles.Count==2,"separate new profile");
  prefs.Routing=json.Deserialize<RouteBook>(json.Serialize(prefs.Routing));
  NormalizeRoutes(prefs);OpenRouting("main");
  Require(ActiveRoute.name=="Работа","persist active profile");
  click(tabs().First());Require(ActiveRoute.name=="1234"&&ActiveRoute.entries.Count==1,"switch to first profile");
  click(tabs().ElementAt(1));save("Дом");
  Require(ActiveRoute.name=="Дом"&&prefs.Routing.profiles[1].name=="Работа","rename only selected");
  click(tabs().ElementAt(2));Require(ActiveRoute.name=="Работа","switch to second profile");
  win.UpdateLayout();RenderExample("route-profiles.png");
  remove();Require(ActiveRoute.name=="Дом"&&ActiveRoute.entries.Count==1,"keep first profile");
  remove();Require(tabs().Count()==1&&ActiveRoute.entries.Count==0,"delete last profile");
  prefs.Routing=json.Deserialize<RouteBook>(json.Serialize(prefs.Routing));NormalizeRoutes(prefs);
  Require(prefs.Routing.profiles.Count==0,"empty profiles after reload");
  OpenRouting("main");click(tabs().Last());save("Основной");
 }
 static void TestRouting(){
  var old=prefs.Routing;bool tun=Net.Tun,kill=Net.Kill;
  try{
   var s=new Preferences{Rules=new List<AppRule>{new AppRule{path=@"C:\Test\Browser.exe",block=true}}};
   NormalizeRoutes(s);NormalizeRoutes(s);
   Require(s.Routing.Selected().custom&&s.Routing.Selected().entries.Count==1,"migration");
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
   TestRouteProfiles();TestRuleList();
   win.UpdateLayout();RenderExample("rules.png");
   OpenRouting("apps");appPicker.Test();TestNewRule();OpenRouting("sets");
   win.UpdateLayout();RenderExample("rule-sets.png");
   Action bulk=()=>((Button)((DockPanel)RouteBody.Children[0]).Children[0]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
   AddRoute("set","Telegram","direct","sets");AddRoute("set","Discord","block","sets");
   bulk();
   Require(ActiveRoute.entries.Count==bundles.Count&&ActiveRoute.entries[0].action=="direct"&&ActiveRoute.entries[1].action=="block","preserve set choices");
   ActiveRoute.entries.Clear();ActiveRoute.custom=false;OpenRouting("sets");
   bulk();AddAllSets();
   Require(ActiveRoute.custom&&ActiveRoute.entries.Count==bundles.Count&&ActiveRoute.entries.All(r=>r.action=="vpn")&&MissingSets().Count==0,"all sets via VPN");
   AddRoute("domain",RouteDomain("*.пример.рф"),"block","main");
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
