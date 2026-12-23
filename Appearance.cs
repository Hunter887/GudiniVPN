using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Animation;
using System.Runtime.InteropServices;
using System.Windows.Interop;
using System.Windows.Automation;
using System.Windows.Shapes;

partial class Gudini {
 static readonly string[] shades={"lavender","#50D5EF","#69DCAD","#FFAB5B","#FF82B7","#8FA7FF"};
 static readonly string[] hues={"Лаванда","Бирюзовый","Мятный","Апельсиновый","Розовый","Голубой"};
 static bool glassLive;
 static Color Raw(string v){return (Color)ColorConverter.ConvertFromString(v);}
 static Color BaseColor(string name){
  if(name=="system")return SystemParameters.WindowGlassColor;
  if(name!=null&&System.Text.RegularExpressions.Regex.IsMatch(name,"^#[0-9a-fA-F]{6}$"))return Raw(name);
  return Raw("#B69BFF");
 }
 static Color Blend(Color a,Color b,double t){
  return Color.FromRgb((byte)(a.R+(b.R-a.R)*t),(byte)(a.G+(b.G-a.G)*t),(byte)(a.B+(b.B-a.B)*t));
 }
 static Color Tone(string hex){
  Color c=Raw(hex);
  if(hex=="#211437")return c;
  if(!prefs.Light&&prefs.Accent=="lavender")return c;
  var accent=BaseColor(prefs.Accent);
  double light=(.3*c.R+.55*c.G+.15*c.B)/255;
  bool colorful=c.B-c.R>32||c.B-c.G>44;
  if(prefs.Light){
   if(light<.31)return Blend(Colors.White,accent,Math.Min(.32,Math.Max(.035,(light-.07)*1.6)));
   if(light<.51)return Blend(Colors.White,accent,.53);
   if(light>.91)return Raw("#1C1829");
   return colorful?Blend(accent,Raw("#131023"),.55):Raw("#584F6D");
  }
  if(light<.31)return Blend(Raw("#100F18"),accent,Math.Max(.03,(light-.055)*.98));
  if(light>.91)return Raw("#FAF9FF");
  return colorful?Blend(accent,Colors.White,.16):Raw("#B0ABBE");
 }
 static Brush AccentFill(){
  var c=BaseColor(prefs.Accent);
  if(prefs.Accent=="lavender")return (Brush)win.FindResource("InitialAccent");
  double lum=(.3*c.R+.55*c.G+.15*c.B)/255;
  if(lum<.56)c=Blend(c,Colors.White,.52);
  return new LinearGradientBrush(Blend(c,Colors.White,.36),c,25);
 }
 static void ApplyAppearance(){
  var keys=win.Resources.Keys.OfType<string>().Where(k=>k.StartsWith("Tone")).ToArray();
  foreach(string key in keys)win.Resources[key]=ColorOf("#"+key.Substring(4));
  win.Resources["Accent"]=AccentFill();
  win.Foreground=ColorOf("#F6F4FF");
  Find<System.Windows.Shapes.Path>("BrandSpark").Fill=new SolidColorBrush(Raw(prefs.Light?"#7344D9":"#F6EEFF"));
  Find<Button>("Settings").Background=ColorOf(Find<Grid>("Preferences").Visibility==Visibility.Visible?"#45356A":"#252137");
  Find<Viewbox>("Art").Visibility=prefs.Art?Visibility.Visible:Visibility.Collapsed;
  var hero=Find<Border>("Hero");
  if(defaultHero==null)defaultHero=hero.Background;
  var accent=BaseColor(prefs.Accent);
  var dark=Raw("#12101E");
  hero.Background=prefs.Accent=="lavender"?defaultHero:new LinearGradientBrush(Blend(dark,accent,.28),dark,90);
  var glow=Find<Border>("Halo");
  if(defaultHalo==null)defaultHalo=glow.Background;
  glow.Background=prefs.Accent=="lavender"?defaultHalo:new RadialGradientBrush{Center=new Point(.5,.44),GradientOrigin=new Point(.5,.44),RadiusX=.54,RadiusY=.44,
   GradientStops=new GradientStopCollection{new GradientStop(accent,0),new GradientStop(Blend(dark,accent,.45),.44),new GradientStop(Color.FromArgb(0,accent.R,accent.G,accent.B),1)}};
  foreach(var wave in Find<Canvas>("Waves").Children.OfType<System.Windows.Shapes.Path>())if(wave.Stroke!=null)wave.Stroke=new SolidColorBrush(Blend(accent,Colors.White,.08));
  var orb=Find<Ellipse>("Orb");
  if(baseOrb==null)baseOrb=orb.Fill;
  inactiveOrb=prefs.Accent=="lavender"?baseOrb:new LinearGradientBrush(Blend(dark,accent,.55),Blend(dark,accent,.09),90);
  orb.Stroke=new SolidColorBrush(Blend(accent,Colors.White,.55));
  orb.Effect=new System.Windows.Media.Effects.DropShadowEffect{BlurRadius=30,Color=accent,Opacity=.65,ShadowDepth=0};
  IndicateConnection(running&&state.Text=="Подключено");
  UpdatePhotos();
  Find<Border>("WinterValley").Background=WinterLandscape(accent);
  FitScene();ApplyFrame();AnimateSky();
  if(Find<Grid>("Manage").Visibility==Visibility.Visible)Cards();
 }
 static Brush defaultHero,defaultHalo,baseOrb;
 [StructLayout(LayoutKind.Sequential)]
 struct FrameMargins { public int Left,Right,Top,Bottom; }
 [DllImport("dwmapi.dll")]
 static extern int DwmExtendFrameIntoClientArea(IntPtr handle,ref FrameMargins margins);
 static readonly RadialGradientBrush aurora=new RadialGradientBrush{
  Center=new Point(.8,.35),GradientOrigin=new Point(.8,.35),RadiusX=.65,RadiusY=.8};
 static readonly SolidColorBrush optionFill=new SolidColorBrush();
 static void Surface(){
  var bg=prefs.Light?Raw("#F3F1FA"):prefs.Black?Colors.Black:Raw("#0D0C16");
  double level=Math.Max(0,Math.Min(100,prefs.Transparency))/100.0;
  var photo=Find<Border>("Wallpaper");
  var glow=Find<Border>("Aurora");
  glow.Background=aurora;
  var accent=BaseColor(prefs.Accent);
  if(aurora.GradientStops.Count==0||aurora.GradientStops[0].Color!=accent){
   aurora.GradientStops=new GradientStopCollection{new GradientStop(accent,0),
    new GradientStop(Color.FromArgb(0,accent.R,accent.G,accent.B),1)};
  }
  glow.Opacity=!prefs.Light&&prefs.Black?0:level*(glassLive||photo.Background!=null?.18:prefs.Light?.46:.30);
  if(glassLive)bg.A=(byte)(255-190*level);
  photo.Opacity=level*(prefs.Light?.38:.50);
  var card=Tone("#191726");
  card.A=(byte)(255-level*(glassLive||photo.Background!=null?95:165));
  optionFill.Color=card;
  Find<Border>("Surface").Background=new SolidColorBrush(bg);
 }
 static bool movingWindow;
 static AnimationClock glowClock;
 static readonly List<AnimationClock> snowClocks=new List<AnimationClock>();
 static AnimationClock MotionClock(AnimationTimeline animation){
  if(animation==null)return null;
  var clock=animation.CreateClock();
  if(movingWindow)clock.Controller.Pause();
  return clock;
 }
 static IntPtr FrameMessage(IntPtr hwnd,int message,IntPtr wp,IntPtr lp,ref bool handled){
  const int enterSizeMove=0x0231,exitSizeMove=0x0232;
  if(message!=enterSizeMove&&message!=exitSizeMove)return IntPtr.Zero;
  bool moving=message==enterSizeMove;
  if(movingWindow==moving)return IntPtr.Zero;
  movingWindow=moving;
  // Suspend only decorative clocks. Windows keeps control of the move/resize loop.
  foreach(var clock in snowClocks.Concat(new[]{glowClock})){
   if(clock==null)continue;
   if(moving)clock.Controller.Pause();else clock.Controller.Resume();
  }
  if(glassLive){
   int backdrop=moving?2:3;
   DwmSetWindowAttribute(hwnd,38,ref backdrop,4);
  }
  return IntPtr.Zero;
 }
 // Frozen tiles repeat at native size without layout or animation timers.
 static Brush WinterTrim(bool lights){
  var tile=new DrawingGroup();
  var bounds=new Rect(0,0,516,lights?55:24);
  using(var dc=tile.Open()){
   dc.DrawRectangle(Brushes.Transparent,null,bounds);
   if(lights){
    var wire=Geometry.Parse("M0 -3 Q129 33 258 -3 Q387 33 516 -3");
    dc.DrawGeometry(null,new Pen(new SolidColorBrush(Raw("#382953")),2.8),wire);
    dc.DrawGeometry(null,new Pen(new SolidColorBrush(Raw("#AE9DD1")),1),wire);
    var colors=new[]{"#FF5261","#FFC053","#3FF2C4","#55ACFF","#F88CFF","#FFD85A","#59DDFF",
                     "#AC83FF","#FF557A","#FFB647","#52EDD4","#59ACFF","#FF638D","#FFDA61"};
    for(int i=0;i<colors.Length;i++){
     double t=(i%7+.5)/7,x=258*((i/7)+t),y=-3+72*t*(1-t);
     var color=Raw(colors[i]);
     var fade=Color.FromArgb(0,color.R,color.G,color.B);
     var glow=new RadialGradientBrush(Color.FromArgb(195,color.R,color.G,color.B),fade);
     glow.GradientStops.Insert(1,new GradientStop(Color.FromArgb(65,color.R,color.G,color.B),.36));
     dc.PushTransform(new RotateTransform(13*Math.Sin(i*4.4)-14*(1-2*t),x,y));
     dc.PushTransform(new TranslateTransform(x,y));
     dc.DrawEllipse(glow,null,new Point(0,10),19,20);
     dc.DrawRoundedRectangle(new SolidColorBrush(Raw("#493558")),new Pen(new SolidColorBrush(Raw("#8B729B")),.65),new Rect(-2.8,-1,5.6,6),1.6,1.6);
     var bulb=new RadialGradientBrush(Colors.White,color){GradientOrigin=new Point(.4,.5),Center=new Point(.4,.5),RadiusX=.48,RadiusY=.68};
     dc.DrawGeometry(bulb,new Pen(new SolidColorBrush(color),.85),Geometry.Parse("M-2.5 4 C-6 9 -3.4 16 0 16 Q4.8 15 3.8 9 L2.5 4Z"));
     dc.DrawEllipse(Brushes.White,null,new Point(-.8,9),1.1,2.7);
     dc.Pop();dc.Pop();
    }
   }else{
    dc.DrawGeometry(new SolidColorBrush(Raw("#AEADDF")),null,Geometry.Parse(
     "M0 15 C49 15 55 8 88 12 S144 18 184 15 Q224 10 247 15 C273 20 306 5 348 13 Q394 20 433 13 T516 15 V24 H0Z"));
    dc.DrawGeometry(new LinearGradientBrush(Colors.White,Raw("#C9D1F8"),90),null,Geometry.Parse(
     "M0 17 C42 17 49 20 79 17 S138 10 169 16 Q217 22 254 15 C288 9 321 19 355 17 S407 11 445 15 Q485 19 516 17 V24 H0Z"));
    var rng=new Random(1225);
    for(int i=0;i<60;i++){
     double r=.35+rng.NextDouble()*.95;
     dc.DrawEllipse(i%3==0?Brushes.Lavender:Brushes.White,null,new Point(3+rng.NextDouble()*510,5+rng.NextDouble()*15),r,r);
    }
   }
  }
  var brush=new DrawingBrush(tile){Viewbox=bounds,Viewport=bounds,ViewboxUnits=BrushMappingMode.Absolute,ViewportUnits=BrushMappingMode.Absolute,TileMode=TileMode.Tile};
  brush.Freeze();return brush;
 }
 static void FitDashboard(){
  var dashboard=Find<Grid>("Dashboard");
  double baseWidth=prefs.Cards?338:390;
  var extra=Math.Min(Math.Max(0,dashboard.ActualWidth-1000)*.26,Math.Max(0,dashboard.ActualHeight-560)*.54);
  Find<ColumnDefinition>("HeroWidth").Width=new GridLength(Math.Round(Math.Min(552,baseWidth+extra)));
 }
 static void FitScene(){
  var area=Find<Grid>("HeroScene");
  double w=area.ActualWidth,h=area.ActualHeight;
  if(w<1||h<1)return;
  var stage=Find<Grid>("HeroStage");
  var valley=Find<Border>("WinterValley");
  bool winter=Find<Viewbox>("Art").Visibility==Visibility.Visible;
  double space=Math.Max(0,h-Math.Min(w*.99,545));
  double landscape=winter?Math.Min(w*.75,Math.Min(h*.42,Math.Max(0,space*.8-35))):0;
  double size=Math.Min(h-landscape,Math.Min(630,w*1.16));
  double top=Math.Max(0,h-size-landscape);
  stage.Height=Math.Round(size);
  stage.Margin=new Thickness(0,Math.Round(top*(winter?.68:.5)),0,0);
  // Fade snow before the status label, accounting for the uniform crop.
  var field=Find<Canvas>("SnowField");
  double scale=Math.Max(w/400,stage.Height/358);
  double end=Math.Min(1,(179+(stage.Height/2-76)/scale)/320);
  double start=Math.Max(0,(179-stage.Height/2/scale)/320);
  var mask=new LinearGradientBrush{MappingMode=BrushMappingMode.Absolute,StartPoint=new Point(0,0),EndPoint=new Point(0,320)};
  mask.GradientStops.Add(new GradientStop(Colors.Transparent,start));
  mask.GradientStops.Add(new GradientStop(Colors.White,start+.09));
  mask.GradientStops.Add(new GradientStop(Colors.White,end-.14));
  mask.GradientStops.Add(new GradientStop(Colors.Transparent,end));
  mask.Freeze();field.OpacityMask=mask;
  area.Clip=new RectangleGeometry(new Rect(0,0,w,h+26),25,25);
  var frame=Find<Viewbox>("PowerFrame");
  frame.MaxHeight=frame.MaxWidth=Math.Round(Math.Min(404,w*.79));
  valley.Visibility=landscape>22?Visibility.Visible:Visibility.Collapsed;
  valley.Height=Math.Round(Math.Min(w*.87,h-stage.Height-stage.Margin.Top+Math.Min(w*.22,115)));
  valley.Opacity=Math.Min(1,Math.Max(0,(landscape-22)/80));
 }
 // A single frozen vector drawing. Only the snow above it is animated.
 static Brush WinterLandscape(Color accent){
  var art=new DrawingGroup();
  var random=new Random(1224);
  Color night=Raw("#151322");
  Func<double,Color> shade=t=>t<=1?Blend(night,accent,t):Blend(accent,Colors.White,t-1);
  Func<double,Brush> ink=t=>new SolidColorBrush(shade(t));
  using(var dc=art.Open()){
   var sky=new RadialGradientBrush{Center=new Point(.49,.6),GradientOrigin=new Point(.49,.6),RadiusX=.65,RadiusY=.52};
   sky.GradientStops.Add(new GradientStop(shade(1.38),0));
   sky.GradientStops.Add(new GradientStop(shade(.65),.37));
   sky.GradientStops.Add(new GradientStop(Color.FromArgb(0,night.R,night.G,night.B),1));
   dc.DrawRectangle(sky,null,new Rect(0,0,500,310));
   for(int i=0;i<115;i++){
    double x=random.Next(500),y=random.Next(35,187),r=random.NextDouble()*1.1;
    dc.DrawEllipse(ink(.55+random.NextDouble()),null,new Point(x,y),r,r);
   }
   Action<double,string> shape=(tone,path)=>dc.DrawGeometry(ink(tone),null,Geometry.Parse(path));
   shape(.55,"M0 148 L40 122 90 156 125 142 154 159 175 153 212 174 244 154 258 161 289 140 332 163 405 112 500 165 V310 H0Z");
   shape(1.24,"M224 166 L244 154 258 161 289 140 325 159 294 148 291 154 280 150 259 166 245 159 Z");
   shape(.34,"M0 118 L32 135 72 92 87 108 95 106 122 132 134 130 170 165 205 175 217 169 274 204 352 139 371 143 390 120 402 124 444 79 458 98 464 96 500 132 V310 H0Z");
   shape(.77,"M32 135 L72 92 56 135 25 174 0 157 0 118Z M70 154 L95 106 82 145 87 146 51 185Z M296 187 L352 139 334 178 316 179 289 210Z M351 162 L390 120 375 160 343 192Z M388 140 L444 79 425 131 413 136 391 173 347 203Z");
   shape(1.47,"M29 139 L72 92 87 108 95 106 122 132 98 117 94 124 91 113 81 118 72 104 70 123 64 115 56 128 53 123Z M389 139 L444 79 458 98 464 96 500 132 469 111 467 119 458 104 455 110 445 92 433 119 431 108 420 125 416 121Z M317 170 L352 139 371 143 390 120 401 124 391 127 382 143 381 137 373 151 352 144 343 157 344 151Z");
   shape(.18,"M0 137 Q72 163 121 198 L171 190 259 224 356 174 388 184 500 136 V310 H0Z");
   shape(.4,"M103 198 L201 208 253 197 306 191 367 198 317 217 235 214 213 222Z");
   shape(.93,"M170 207 L254 204 315 199 284 205 249 207 265 211Z");
   for(int layer=0;layer<3;layer++){
    Brush trees=ink(new[]{.19,.1,.015}[layer]);
    for(double x=-3;x<=510;x+=1+random.NextDouble()*(layer+1)*2){
     double edge=Math.Abs(x-250)/250;
     double y=223+layer*31-edge*edge*63+8*Math.Sin(x*.034+layer*2);
     double ht=(.42+random.NextDouble()*.65)*(10+layer*layer*16)*(edge+.28);
     dc.DrawRectangle(trees,null,new Rect(x-3,y-1,15,316-y));
     for(int b=0;b<5;b++){
      double a=y-ht+b*ht*.16,dx=ht*(.08+b*.033);
      var g=new StreamGeometry();
      using(var c=g.Open()){
       c.BeginFigure(new Point(x,a),true,true);
       c.LineTo(new Point(x+dx,a+ht*.31),false,false);
       c.LineTo(new Point(x,a+ht*.24),false,false);
       c.LineTo(new Point(x-dx,a+ht*.31),false,false);
      }
      g.Freeze();dc.DrawGeometry(trees,null,g);
     }
    }
    if(layer==1)for(int i=0;i<43;i++){
     double x=150+random.NextDouble()*172,y=228+random.NextDouble()*12;
     dc.DrawEllipse(new SolidColorBrush(Raw("#FFE1B1")),null,new Point(x,y),1,.8);
    }
   }
   var fade=new LinearGradientBrush(Color.FromArgb(0,night.R,night.G,night.B),night,90);
   dc.DrawRectangle(fade,null,new Rect(0,245,500,70));
  }
  var brush=new DrawingBrush(art){ViewboxUnits=BrushMappingMode.Absolute,Viewbox=new Rect(0,0,500,310),Stretch=Stretch.Fill};
  brush.Freeze();return brush;
 }
 static void TestDashboardSizes(){
  var root=Find<Grid>("Root");
  var original=root.RenderSize;
  try{
   foreach(var size in new[]{new Size(930,640),new Size(1920,1080),new Size(2560,1440)}){
    root.Width=size.Width;root.Height=size.Height;root.UpdateLayout();
    root.Arrange(new Rect(size));
    Require(root.ActualWidth==size.Width&&root.ActualHeight==size.Height,"preview dimensions");
    var stage=Find<Grid>("HeroStage");
    var art=Find<Canvas>("Sky");
    var transform=art.TransformToAncestor(stage);
    var a=transform.Transform(new Point(0,0));
    Require(Math.Abs((transform.Transform(new Point(10,0))-a).Length-(transform.Transform(new Point(0,10))-a).Length)<.03,"uniform winter scene");
    var frame=new RenderTargetBitmap((int)size.Width,(int)size.Height,96,96,PixelFormats.Pbgra32);
    frame.Render(root);
    var image=new PngBitmapEncoder();image.Frames.Add(BitmapFrame.Create(frame));
    using(var file=File.Create("dashboard-"+size.Width+".png"))image.Save(file);
    if(size.Width==2560){
     var hero=Find<Border>("Hero");
     var panel=new RenderTargetBitmap((int)hero.ActualWidth,(int)hero.ActualHeight,96,96,PixelFormats.Pbgra32);
     var visual=new DrawingVisual();
     using(var dc=visual.RenderOpen())dc.DrawRectangle(new VisualBrush(hero),null,new Rect(hero.RenderSize));
     panel.Render(visual);
     var png=new PngBitmapEncoder();png.Frames.Add(BitmapFrame.Create(panel));
     using(var file=File.Create("winter-panel.png"))png.Save(file);
    }
   }
  }finally{root.Width=root.Height=Double.NaN;root.Measure(original);root.Arrange(new Rect(original));root.UpdateLayout();}
 }
 static void SetupFrame(){
  Find<Grid>("Dashboard").SizeChanged+=(s,e)=>FitDashboard();
  Find<Grid>("HeroScene").SizeChanged+=(s,e)=>FitScene();
  Find<Border>("WinterLights").Background=WinterTrim(true);
  Find<Border>("SnowBank").Background=WinterTrim(false);
  win.SourceInitialized+=(s,e)=>HwndSource.FromHwnd(new WindowInteropHelper(win).Handle).AddHook(FrameMessage);
  win.StateChanged+=(s,e)=>AnimateSky();
  win.IsVisibleChanged+=(s,e)=>AnimateSky();
  win.Closed+=(s,e)=>SystemParameters.StaticPropertyChanged-=OnStyleChanged;
  SystemParameters.StaticPropertyChanged+=OnStyleChanged;
 }
 static void OnStyleChanged(object sender,System.ComponentModel.PropertyChangedEventArgs e){
  if(e.PropertyName=="WindowGlassColor"&&prefs.Accent=="system"&&!closing)win.Dispatcher.BeginInvoke(new Action(()=>{ApplySettings();RedrawOptions();}));
 }
 static void ApplyFrame(){
  var handle=new WindowInteropHelper(win).Handle;
  glassLive=false;
  if(handle!=IntPtr.Zero){
   ThemeWindow();
   bool glass=prefs.Glass&&(prefs.Light||!prefs.Black)&&!SystemParameters.HighContrast;
   int mode=glass?(movingWindow?2:3):1;
   bool supported=DwmSetWindowAttribute(handle,38,ref mode,4)==0;
   int edge=glass&&supported?-1:0;
   var margins=new FrameMargins{Left=edge,Right=edge,Top=edge,Bottom=edge};
   glassLive=DwmExtendFrameIntoClientArea(handle,ref margins)==0&&glass&&supported;
   var source=HwndSource.FromHwnd(handle);
   if(source!=null&&source.CompositionTarget!=null)source.CompositionTarget.BackgroundColor=glassLive?Colors.Transparent:Raw(prefs.Light?"#F3F1FA":"#0D0C16");
  }
  Surface();
 }
 static void AnimateSky(){
  bool active=prefs.Animate&&win.IsVisible&&win.WindowState!=WindowState.Minimized;
  bool animateGlow=active&&Find<Border>("Aurora").Opacity>0;
  if(animateGlow!=aurora.HasAnimatedProperties){
   PointAnimation drift=null;
   if(animateGlow){
    drift=new PointAnimation(new Point(.84,.24),new Point(.18,.78),TimeSpan.FromSeconds(5)){
     AutoReverse=true,RepeatBehavior=RepeatBehavior.Forever,EasingFunction=new SineEase{EasingMode=EasingMode.EaseInOut}};
    Timeline.SetDesiredFrameRate(drift,30);
   }
   glowClock=MotionClock(drift);
   aurora.ApplyAnimationClock(RadialGradientBrush.CenterProperty,glowClock);
   aurora.ApplyAnimationClock(RadialGradientBrush.GradientOriginProperty,glowClock);
  }
  var field=Find<Canvas>("SnowField");
  if(field.Children.Count==0){
   var random=new Random(731);
   AddSnow(field,random,75,.85,24);
   AddSnow(field,random,36,1.5,15);
   AddSnow(field,random,20,2.2,10);
  }
  bool falling=active&&!RoutingVisible&&Find<Viewbox>("Art").Visibility==Visibility.Visible&&Find<Grid>("Preferences").Visibility!=Visibility.Visible;
  if(falling==(snowClocks.Count!=0))return;
  snowClocks.Clear();
  foreach(Rectangle layer in field.Children){
   var move=(TranslateTransform)layer.RenderTransform;
   AnimationClock vertical=null,horizontal=null;
   if(falling){
    int seconds=(int)layer.Tag;
    double wind=seconds==24?6:seconds==15?-9:12;
    var fall=new DoubleAnimation(-320,0,TimeSpan.FromSeconds(seconds)){RepeatBehavior=RepeatBehavior.Forever};
    var drift=new DoubleAnimation(-wind,wind,TimeSpan.FromSeconds(2+seconds*.09)){
     AutoReverse=true,RepeatBehavior=RepeatBehavior.Forever,EasingFunction=new SineEase{EasingMode=EasingMode.EaseInOut}};
    Timeline.SetDesiredFrameRate(fall,30);Timeline.SetDesiredFrameRate(drift,30);
    vertical=MotionClock(fall);horizontal=MotionClock(drift);
    snowClocks.Add(vertical);snowClocks.Add(horizontal);
   }
   move.ApplyAnimationClock(TranslateTransform.YProperty,vertical);
   move.ApplyAnimationClock(TranslateTransform.XProperty,horizontal);
  }
 }
 static void AddSnow(Canvas field,Random random,int count,double scale,int seconds){
  // Two identical vertical tiles scroll behind the button. Padding covers sideways drift.
  var drawing=new DrawingGroup();
  using(var dc=drawing.Open()){
   var ice=new Pen(Brushes.White,1.05){StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round};
   var branch=Geometry.Parse("M0 0 L0 -6.8 M-2 -5.6 L0 -3.6 L2 -5.6");
   var halo=new RadialGradientBrush(Color.FromArgb(125,215,229,255),Color.FromArgb(0,215,229,255));
   for(int i=0;i<count;i++){
    double x=10+random.NextDouble()*420;
    double y=10+(i+random.NextDouble())*300/count;
    double r=scale*(.72+.46*random.NextDouble());
    var p=new Point(x,y);
    dc.PushOpacity((seconds==24?.28:.55)+.4*random.NextDouble());
    if(seconds==10&&i%2==0){
     dc.DrawEllipse(halo,null,p,9,9);
     dc.PushTransform(new TranslateTransform(x,y));
     dc.PushTransform(new ScaleTransform(r/2.3,r/2.3));
     double angle=random.NextDouble()*60;
     for(int arm=0;arm<6;arm++){
      dc.PushTransform(new RotateTransform(angle+arm*60));
      dc.DrawGeometry(null,ice,branch);dc.Pop();
     }
     dc.Pop();dc.Pop();
    }else{
     if(seconds!=24)dc.DrawEllipse(halo,null,p,r*2.6,r*2.6);
     dc.DrawEllipse(Brushes.White,null,p,r,r);
    }
    dc.Pop();
   }
  }
  var tile=new Rect(0,0,440,320);
  var snow=new DrawingBrush(drawing){ViewboxUnits=BrushMappingMode.Absolute,Viewbox=tile,
   ViewportUnits=BrushMappingMode.Absolute,Viewport=tile,TileMode=TileMode.Tile};
  snow.Freeze();
  var layer=new Rectangle{Width=440,Height=640,Fill=snow,CacheMode=new BitmapCache(1.5),Tag=seconds,RenderTransform=new TranslateTransform()};
  Canvas.SetLeft(layer,-20);field.Children.Add(layer);
 }
 static void ShowPowerRunner(bool active){
  var runner=Find<Canvas>("PowerRunner");
  var rotation=(RotateTransform)runner.RenderTransform;
  if(active){
   if(runner.Visibility==Visibility.Visible)return;
   runner.Visibility=Visibility.Visible;
   if(SystemParameters.ClientAreaAnimation)
    rotation.BeginAnimation(RotateTransform.AngleProperty,new DoubleAnimation(0,360,TimeSpan.FromSeconds(1.15)){
     RepeatBehavior=RepeatBehavior.Forever
    });
  }else{
   rotation.BeginAnimation(RotateTransform.AngleProperty,null);
   runner.Visibility=Visibility.Collapsed;
  }
 }
 static void TestSnowfall(){
  var layers=Find<Canvas>("SnowField").Children.Cast<Rectangle>().ToArray();
  Require(layers.Length==3&&layers.All(r=>r.CacheMode is BitmapCache),"cached snow layers");
  var move=(TranslateTransform)layers[2].RenderTransform;
  WaitUi(()=>move.Y< -10);
  double y=move.Y;
  WaitUi(()=>move.Y-y>8);
  Require(Math.Abs(move.X)<=12&&layers.All(r=>((TranslateTransform)r.RenderTransform).Y<0),"snow falls with bounded drift");
  RenderExample("snow.png");
  bool handled=false;
  var hwnd=new WindowInteropHelper(win).Handle;
  FrameMessage(hwnd,0x231,IntPtr.Zero,IntPtr.Zero,ref handled);
  WaitUi(()=>glowClock.IsPaused&&snowClocks.Count==6&&snowClocks.All(c=>c.IsPaused));
  y=move.Y;double x=move.X;
  var center=aurora.Center;
  var elapsed=System.Diagnostics.Stopwatch.StartNew();
  WaitUi(()=>elapsed.ElapsedMilliseconds>180);
  Require(!handled&&move.Y==y&&move.X==x&&center==aurora.Center,"stable window during move");
  FrameMessage(hwnd,0x232,IntPtr.Zero,IntPtr.Zero,ref handled);
  WaitUi(()=>!glowClock.IsPaused&&move.Y-y>2);
  Require(snowClocks.All(c=>!c.IsPaused),"animation resumed after move");
  prefs.Animate=false;AnimateSky();
  Require(!move.HasAnimatedProperties&&snowClocks.Count==0,"snow stopped");
  prefs.Animate=true;AnimateSky();
  Require(move.HasAnimatedProperties&&snowClocks.Count==6,"snow resumed");
 }
 static readonly Dictionary<string,BitmapSource> pictures=new Dictionary<string,BitmapSource>();
 static BitmapSource Picture(string path,bool avatar){
  if(string.IsNullOrEmpty(path)||path.StartsWith(@"\\")||!System.IO.Path.IsPathRooted(path))return null;
  try{
   string key=(avatar?"A":"B")+path;
   BitmapSource result;
   if(pictures.TryGetValue(key,out result))return result;
   using(var fs=File.OpenRead(path)){
    var image=new BitmapImage();image.BeginInit();image.StreamSource=fs;image.DecodePixelWidth=avatar?180:1800;image.CacheOption=BitmapCacheOption.OnLoad;image.EndInit();image.Freeze();
    pictures[key]=image;return image;
   }
  }catch{return null;}
 }
 static void UpdatePhotos(){
  var wallpaper=Find<Border>("Wallpaper");var avatar=Find<Ellipse>("Avatar");
  var bg=Picture(prefs.Photo,false);var face=Picture(prefs.Avatar,true);
  wallpaper.Background=bg==null?null:new ImageBrush(bg){Stretch=Stretch.UniformToFill};

  if(bg!=null){
   Find<Border>("Hero").Background=new ImageBrush(bg){Stretch=Stretch.UniformToFill};
   Find<Border>("Halo").Background=new SolidColorBrush(Color.FromArgb(142,12,10,26));
   Find<Viewbox>("Art").Visibility=Visibility.Collapsed;
  }
  avatar.Visibility=face==null?Visibility.Collapsed:Visibility.Visible;
  avatar.Fill=face==null?null:new ImageBrush(face){Stretch=Stretch.UniformToFill};
 }
 static void SelectPicture(bool avatar,bool remove){
  string path="";
  if(!remove){
   var dialog=new Microsoft.Win32.OpenFileDialog{Title=avatar?"Аватар":"Фон Gudini",Filter="Изображения|*.png;*.jpg;*.jpeg;*.bmp"};
   if(dialog.ShowDialog(win)!=true)return;
   path=dialog.FileName;
   if(Picture(path,avatar)==null){info.Text="Не удалось открыть изображение. Выберите локальный PNG или JPEG.";return;}
  }
  if(avatar)prefs.Avatar=path;else prefs.Photo=path;
  pictures.Clear();ApplyLook();
 }
 static void RedrawOptions(){
  if(Find<Grid>("Preferences").Visibility!=Visibility.Visible)return;
  var viewer=Find<ScrollViewer>("SettingsScroll");
  double offset=viewer.VerticalOffset;
  ShowOptions();viewer.UpdateLayout();viewer.ScrollToVerticalOffset(offset);
 }
 static void ApplyLook(){ApplySettings();SaveSettings();RedrawOptions();}
 static void Editor(string icon,string title,string hint,Func<FrameworkElement> make){
  options.Add(new Setting{Group=0,Icon=icon,Title=title,Description=hint,Editor=make});
 }
 static StackPanel Horizontal(){return new StackPanel{Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(12,0,0,0)};}
 static FrameworkElement Segments(string a,string b,bool second,Action<bool> apply){
  var line=Horizontal();line.Margin=new Thickness(3);
  for(int n=0;n<2;n++){
   bool value=n==1;
   var button=new Button{Content=value?b:a,Height=32,FontSize=13,Background=value==second?(Brush)win.FindResource("Accent"):Brushes.Transparent,Foreground=ColorOf(value==second?"#211437":"#CDC4E4")};
   button.Click+=(s,e)=>{apply(value);ApplyLook();};line.Children.Add(button);
  }
  return new Border{Child=line,Background=ColorOf("#29263B"),CornerRadius=new CornerRadius(13)};
 }
 static FrameworkElement PhotoEditor(bool avatar){
  var line=Horizontal();var source=Picture(avatar?prefs.Avatar:prefs.Photo,avatar);
  if(source!=null)line.Children.Add(new Border{Width=34,Height=34,CornerRadius=new CornerRadius(avatar?17:8),Background=new ImageBrush(source){Stretch=Stretch.UniformToFill},Margin=new Thickness(0,0,8,0)});
  var pick=new Button{Content="Выбрать",Height=34,FontSize=13};pick.Click+=(s,e)=>SelectPicture(avatar,false);line.Children.Add(pick);
  var remove=new Button{Content="Убрать",Height=34,FontSize=13,Margin=new Thickness(7,0,0,0),IsEnabled=!string.IsNullOrEmpty(avatar?prefs.Avatar:prefs.Photo)};remove.Click+=(s,e)=>SelectPicture(avatar,true);line.Children.Add(remove);
  return line;
 }
 static FrameworkElement Palette(){
  var line=Horizontal();
  for(int n=0;n<shades.Length;n++){
   string name=shades[n];var c=BaseColor(name);
   var swatch=new Border{Width=30,Height=30,CornerRadius=new CornerRadius(15),Background=new SolidColorBrush(c),BorderBrush=ColorOf("#F6F4FF"),BorderThickness=new Thickness(prefs.Accent==name?2:0)};
   if(prefs.Accent==name){var tick=Glyph("\uE73E",13);tick.Foreground=Brushes.Black;swatch.Child=tick;}
   var button=new Button{Width=36,Height=36,ToolTip=hues[n],Content=swatch,Template=(ControlTemplate)win.FindResource("Swatch")};
   AutomationProperties.SetName(button,hues[n]);button.Click+=(s,e)=>{prefs.Accent=name;ApplyLook();};line.Children.Add(button);
  }
  var custom=new Button{Content=Glyph("\uE790",16),ToolTip="Свой цвет",Margin=new Thickness(5,0,5,0),Height=34};
  custom.Click+=(s,e)=>{
   using(var picker=new System.Windows.Forms.ColorDialog{FullOpen=true}){
    var old=BaseColor(prefs.Accent);picker.Color=System.Drawing.Color.FromArgb(old.R,old.G,old.B);
    if(picker.ShowDialog()!=System.Windows.Forms.DialogResult.OK)return;
    prefs.Accent=String.Format("#{0:X2}{1:X2}{2:X2}",picker.Color.R,picker.Color.G,picker.Color.B);ApplyLook();
   }
  };line.Children.Add(custom);
  var system=new Button{Content="Как в Windows",FontSize=12,Height=34};
  if(!shades.Contains(prefs.Accent)&&prefs.Accent!="system")custom.Background=new SolidColorBrush(BaseColor(prefs.Accent));
  if(prefs.Accent=="system"){system.Background=(Brush)win.FindResource("Accent");system.Foreground=ColorOf("#211437");}
  system.Click+=(s,e)=>{prefs.Accent="system";ApplyLook();};line.Children.Add(system);return line;
 }
 static FrameworkElement GlassLevel(){
  var line=Horizontal();
  var label=new TextBlock{Width=53,VerticalAlignment=VerticalAlignment.Center,Text=prefs.Transparency+" %",FontWeight=FontWeights.SemiBold,Foreground=ColorOf("#CBB3FF")};
  var slider=new Slider{IsMoveToPointEnabled=true,Minimum=0,Maximum=100,Value=prefs.Transparency,Width=172,IsSnapToTickEnabled=true,TickFrequency=1,VerticalAlignment=VerticalAlignment.Center,Style=(Style)win.FindResource("Range")};
  AutomationProperties.SetName(slider,"Прозрачность фона");
  slider.ValueChanged+=(s,e)=>{prefs.Transparency=(int)slider.Value;label.Text=prefs.Transparency+" %";Surface();AnimateSky();SaveSettings();};
  line.Children.Add(label);line.Children.Add(slider);return line;
 }
 static void AppearanceOptions(){
  Editor("\uE706","Тема","Светлая или тёмная палитра Gudini.",()=>Segments("Светлая","Тёмная",!prefs.Light,v=>prefs.Light=!v));
  Option(0,"\uE81E","Прозрачность (стекло)","Матовое стекло",()=>prefs.Glass,v=>prefs.Glass=v);
  Editor("\uECA5","Вид серверов","Карточки по странам с избранными серверами вверху.",()=>Segments("Список","Карточки",prefs.Cards,v=>prefs.Cards=v));
  Editor("\uE9E9","Прозрачность фона","Чем выше значение, тем лучше виден фон за карточками.",GlassLevel);
  Option(0,"\uE945","Анимация фона",null,()=>prefs.Animate,v=>prefs.Animate=v);
  Editor("\uE790","Акцентный цвет","Цвет кнопок, значков и выделения.",Palette);
  Option(0,"\uE708","Чистый чёрный","Чёрный фон в тёмной теме для OLED. Имеет приоритет над стеклом.",()=>prefs.Black,v=>prefs.Black=v);
  Editor("\uEB9F","Своё фото на фон","Локальное изображение под элементами интерфейса.",()=>PhotoEditor(false));
  Editor("\uE77B","Аватар","Фотография в левом нижнем углу окна.",()=>PhotoEditor(true));
 }
 static string GlassHint(){
  if(!prefs.Light&&prefs.Black)return "Отключите «Чистый чёрный», чтобы видеть эффект стекла.";
  if(prefs.Glass&&!glassLive)return "Стекло недоступно в этой конфигурации Windows. Фон остаётся непрозрачным.";
  return "Матовое стекло рабочего стола. Эффект зависит от настроек Windows.";
 }
 static void RenderExample(string path){
  var frame=new RenderTargetBitmap((int)win.ActualWidth,(int)win.ActualHeight,96,96,PixelFormats.Pbgra32);
  frame.Render(win);var png=new PngBitmapEncoder();png.Frames.Add(BitmapFrame.Create(frame));
  using(var f=File.Create(path))png.Save(f);
 }
 static void TestAppearance(){
  category=0;ShowOptions();win.UpdateLayout();
  var viewer=Find<ScrollViewer>("SettingsScroll");
  var slider=optionsPanel.Children.OfType<Border>().Select(row=>row.Child).OfType<DockPanel>()
   .SelectMany(row=>row.Children.OfType<StackPanel>()).SelectMany(panel=>panel.Children.OfType<Slider>()).Single();
  double previous=slider.Value;
  slider.Value=0;win.UpdateLayout();
  Require(!aurora.HasAnimatedProperties&&optionFill.Color.A==255&&Find<Border>("Wallpaper").Opacity==0,"opaque settings");
  RenderExample("settings-opaque.png");
  slider.Value=100;win.UpdateLayout();
  Require(Find<Border>("Aurora").Opacity>0&&optionFill.Color.A<150&&Find<Border>("Wallpaper").Opacity>0,"transparent settings");
  Require(optionsPanel.Children.OfType<Border>().Any(row=>row.Background==optionFill),"live settings brush");
  RenderExample("settings-transparent.png");
  slider.Value=previous;
  Require(aurora.HasAnimatedProperties,"settings animation started");
  RenderExample("animation-start.png");
  var start=aurora.Center;
  WaitUi(()=>Math.Abs(aurora.Center.X-start.X)>.22);
  RenderExample("animation-moving.png");
  prefs.Animate=false;AnimateSky();
  Require(!aurora.HasAnimatedProperties&&aurora.Center==new Point(.8,.35),"settings animation stopped");
  RenderExample("animation-static.png");
  prefs.Animate=true;AnimateSky();
  viewer.ScrollToVerticalOffset(375);win.UpdateLayout();
  RenderExample("appearance-colors.png");
  category=0;query.Clear();
  prefs.Light=true;prefs.Accent="#50D5EF";prefs.Cards=true;ApplySettings();category=0;ShowOptions();win.UpdateLayout();
  Require(all[0].MinRow>0&&prefs.Light,"light theme");
  var bmp=new RenderTargetBitmap((int)win.ActualWidth,(int)win.ActualHeight,96,96,PixelFormats.Pbgra32);
  bmp.Render(win);var png=new PngBitmapEncoder();png.Frames.Add(BitmapFrame.Create(bmp));
  using(var f=File.Create("appearance-light.png"))png.Save(f);
  SetScreen(false);var oldSearch=search.Text;search.Clear();
  for(int j=0;j<all.Count;j++)all[j].Set(32+j*18);
  Details();win.UpdateLayout();RenderExample("light-servers.png");search.Text=oldSearch;
  SetScreen(true);win.UpdateLayout();
  prefs.Photo=System.IO.Path.GetFullPath("preview.png");prefs.Avatar=prefs.Photo;UpdatePhotos();
  Require(Find<Ellipse>("Avatar").IsVisible&&Find<Border>("Wallpaper").Background!=null,"photos");
  prefs.Glass=true;ApplyFrame();win.UpdateLayout();
  Require(win.WindowStyle==WindowStyle.SingleBorderWindow,"system frame");
  prefs.Light=false;prefs.Black=true;ApplyFrame();Require(!glassLive,"oled");
  prefs=new Preferences();ApplySettings();ShowOptions();
 }
}
