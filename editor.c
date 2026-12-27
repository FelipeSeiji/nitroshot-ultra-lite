// Linux/X11. Build: cc -Os editor.c -o nitroshot-edit -lX11 -lpng -lm
#define _GNU_SOURCE
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <png.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <errno.h>
#include <limits.h>
#include <dirent.h>
#include <sys/stat.h>
#include <unistd.h>
#include <fcntl.h>
#include <stdio.h>

// Prefer an unnamed, reclaimable file on the cache filesystem. On many
// desktops /tmp is tmpfs, which keeps even cold image rows in memory.
static FILE *scratch_rows(void) {
    const char *cache = getenv("XDG_CACHE_HOME");
    char path[PATH_MAX];
    if (!cache || cache[0] != '/') {
        const char *home = getenv("HOME");
        if (!home || home[0] != '/' ||
            snprintf(path, sizeof path, "%s/.cache", home) >= (int)sizeof path)
            return tmpfile();
        cache = path;
    }
    int fd = open(cache, O_TMPFILE | O_RDWR | O_CLOEXEC, 0600);
    if (fd < 0) return tmpfile();
    FILE *file = fdopen(fd, "w+b");
    if (!file) close(fd);
    return file;
}

#define BAR 44
#define MIN(a,b) ((a)<(b)?(a):(b))
#define MAX(a,b) ((a)>(b)?(a):(b))
typedef struct {int tool,x,y,u,v;} Mark;
static Mark history[1024],drag;
static int count,tool,down,W,H,dw,dh,ww;
static Display *d;
static Window win;
static GC gc;
static XImage *line;
static FILE *rows;
static unsigned char pixels[65536];
static char filename[PATH_MAX],outname[PATH_MAX];
static const char *labels[]={"Retangulo","Seta","Cobrir","Recortar","Desfazer","Salvar copia"};
static void box(int x,int y,int w,int h,unsigned color){
    XSetForeground(d,gc,color); XFillRectangle(d,win,gc,x,y,w,h);
}
static void text(int x,int y,const char*s,unsigned color){
    XSetForeground(d,gc,color);XDrawString(d,win,gc,x,y,s,strlen(s));
}
static void title(const char*s){XStoreName(d,win,s);}
static int load(void){
    FILE *in=fopen(filename,"rb");
    if(!in)return 0;
    png_structp p=png_create_read_struct(PNG_LIBPNG_VER_STRING,NULL,NULL,NULL);
    png_infop info=p?png_create_info_struct(p):NULL;
    int ok=0;
    if(!info || setjmp(png_jmpbuf(p)))goto end;
    png_init_io(p,in);png_set_user_limits(p,16384,65535);
    png_read_info(p,info);
    W=png_get_image_width(p,info);H=png_get_image_height(p,info);
    if((long)W*H>100000000)goto end;
    int type=png_get_color_type(p,info);
    png_set_expand(p);png_set_strip_16(p);png_set_gray_to_rgb(p);
    if(!(type&PNG_COLOR_MASK_ALPHA)&&!png_get_valid(p,info,PNG_INFO_tRNS))
        png_set_filler(p,255,PNG_FILLER_AFTER);
    int passes=png_set_interlace_handling(p);
    png_read_update_info(p,info);
    if(png_get_rowbytes(p,info)!=(size_t)W*4)goto end;
    rows=scratch_rows();
    if(!rows)goto end;
    for(int k=0;k<passes;k++){
        for(int y=0;y<H;y++){
            off_t pos=(off_t)y*W*4;
            if(k && pread(fileno(rows),pixels,4*W,pos)!=4*W)goto end;
            png_read_row(p,pixels,NULL);
            if(pwrite(fileno(rows),pixels,4*W,pos)!=4*W)goto end;
        }
    }
    png_read_end(p,NULL);ok=1;
end:
    if(p)png_destroy_read_struct(&p,&info,NULL);
    fclose(in);return ok;
}
static void stroke(int row,int x,int y,int u,int v){
    if(row<MIN(y,v)-2||row>MAX(y,v)+2)return;
    int dx=abs(u-x),dy=-abs(v-y),sx=x<u?1:-1,sy=y<v?1:-1,e=dx+dy;
    for(;;){
        if(abs(y-row)<=2)for(int i=MAX(0,x-2);i<=MIN(W-1,x+2);i++)
            memcpy(pixels+4*i,"\xeb\x26\x1f\xff",4);
        if(x==u&&y==v)break;
        int t=2*e;
        if(t>=dy){e+=dy;x+=sx;}
        if(t<=dx){e+=dx;y+=sy;}
    }
}
static int compose(int y,int preview){
    if(pread(fileno(rows),pixels,4*W,(off_t)y*W*4)!=W*4)return 0;
    for(int i=0;i<count;i++){
        Mark a=history[i];
        int x=MIN(a.x,a.u),u=MAX(a.x,a.u),t=MIN(a.y,a.v),v=MAX(a.y,a.v);
        if(a.tool==2){
            if(y>=t&&y<v)for(int j=x;j<u;j++)memcpy(pixels+4*j,"\0\0\0\xff",4);
        }else if(a.tool==1){
            if(y<t-26||y>v+26)continue;
            stroke(y,a.x,a.y,a.u,a.v);
            double angle=atan2(a.v-a.y,a.u-a.x);
            for(int j=-1;j<=1;j+=2)
                stroke(y,a.u,a.v,a.u-22*cos(angle+j*.45),a.v-22*sin(angle+j*.45));
        }else if(a.tool==0||preview){
            if(y<t-2||y>v+2)continue;
            for(int j=MAX(0,x-2);j<MIN(W,u+2);j++)
                if(abs(y-t)<2||abs(y-v)<2||abs(j-x)<2||abs(j-u)<2)
                    memcpy(pixels+4*j,a.tool==3?"\x32\xdf\xb2\xff":"\xeb\x26\x1f\xff",4);
        }
    }
    return 1;
}
static int save(void){
    int x=0,y=0,w=W,h=H;
    for(int i=0;i<count;i++){
        Mark a=history[i];
        if(a.tool==3&&a.u!=a.x&&a.y!=a.v){
            x=MIN(a.x,a.u);y=MIN(a.y,a.v);w=abs(a.u-a.x);h=abs(a.v-a.y);
        }
    }
    int len=strlen(filename);
    if(len>=4&&!strcasecmp(filename+len-4,".png"))len-=4;
    FILE *out=NULL;
    for(int n=1;n<10000;n++){
        if(snprintf(outname,sizeof outname,"%.*s-editada-%d.png",len,filename,n)>=(int)sizeof outname)return 0;
        out=fopen(outname,"wbx");
        if(out||errno!=EEXIST)break;
    }
    if(!out)return 0;
    png_structp p=png_create_write_struct(PNG_LIBPNG_VER_STRING,NULL,NULL,NULL);
    png_infop info=p?png_create_info_struct(p):NULL;
    volatile int ok=0;
    if(!info||setjmp(png_jmpbuf(p)))goto done;
    png_init_io(p,out);png_set_compression_level(p,1);png_set_compression_mem_level(p,5);
    png_set_compression_window_bits(p,13);
    png_set_IHDR(p,info,w,h,8,PNG_COLOR_TYPE_RGBA,0,0,0);png_write_info(p,info);
    for(int i=y;i<y+h;i++){
        if(!compose(i,0))goto done;
        png_write_row(p,pixels+4*x);
    }
    png_write_end(p,NULL);ok=1;
done:
    if(p)png_destroy_write_struct(&p,&info);
    if(fclose(out))ok=0;
    if(!ok)unlink(outname);
    return ok;
}
static void redraw(void){
    box(0,0,ww,BAR,0x182434);
    for(int i=0;i<6;i++){
        box(5+104*i,6,99,32,i==tool?0x56e5bc:0x2d4055);
        text(13+104*i,26,labels[i],i==tool?0x102030:0xffffff);
    }
    for(int y=0;y<dh;y++){
        if(!compose((long)y*H/dh,1)){title("Falha ao ler imagem");return;}
        for(int x=0;x<dw;x++){
            unsigned char *p=pixels+4*((long)x*W/dw);
            for(int k=0;k<3;k++)line->data[4*x+k]=(p[2-k]*p[3]+30*(255-p[3]))/255;
        }
        XPutImage(d,win,gc,line,0,0,0,y+BAR,dw,1);
    }
}
static int point(int coord,int view,int image){
    int c=MAX(0,MIN(coord,view));
    return c>=view-1?image:(long)c*image/view;
}
static Atom quit;
static int choose(void){
    char dir[PATH_MAX];
    if(!getcwd(dir,sizeof dir))return 0;
    const char *home=getenv("HOME");
    if(home){
        char path[PATH_MAX];snprintf(path,sizeof path,"%s/Imagens/NitroShot",home);
        if(!chdir(path)&&!getcwd(dir,sizeof dir))return 0;
    }
    char list[18][NAME_MAX+2];int offset=0;
    title("NitroShot | Abrir PNG - roda para navegar");
    for(;;){
        DIR *src=opendir(dir);if(!src)return 0;
        int n=0,skip=offset;
        struct dirent *de;
        while(n<18&&(de=readdir(src))){
            char *s=de->d_name;
            if(s[0]=='.'&&strcmp(s,".."))continue;
            struct stat st;
            if(fstatat(dirfd(src),s,&st,0))continue;
            int folder=S_ISDIR(st.st_mode);
            if(!folder&&(!S_ISREG(st.st_mode)||!strrchr(s,'.')||strcasecmp(strrchr(s,'.'),".png")))continue;
            if(skip){skip--;continue;}
            snprintf(list[n++],sizeof list[0],"%s%s",s,folder?"/":"");
        }
        closedir(src);
        box(0,0,640,490,0x101724);text(12,24,dir,0x56e5bc);
        for(int i=0;i<n;i++)text(15,53+24*i,list[i],0xffffff);
        XEvent e;XNextEvent(d,&e);
        if(e.type==ClientMessage&&(Atom)e.xclient.data.l[0]==quit)return 0;
        if(e.type==KeyPress&&XLookupKeysym(&e.xkey,0)==XK_Escape)return 0;
        if(e.type!=ButtonPress)continue;
        if(e.xbutton.button==4){offset=MAX(0,offset-8);continue;}
        if(e.xbutton.button==5){if(n==18)offset+=8;continue;}
        int i=(e.xbutton.y-36)/24;
        if(e.xbutton.y<36||i>=n)continue;
        char *name=list[i];
        if(snprintf(filename,sizeof filename,"%s/%s",dir,name)>=(int)sizeof filename)continue;
        if(name[strlen(name)-1]!='/')return 1;
        if(!chdir(filename)&&getcwd(dir,sizeof dir))offset=0;
    }
}
int main(int argc,char **argv){
    d=XOpenDisplay(NULL);if(!d)return 1;
    int screen=DefaultScreen(d);
    if(DefaultDepth(d,screen)!=24)return 1;
    win=XCreateSimpleWindow(d,DefaultRootWindow(d),0,0,640,490,0,0,0x101724);
    gc=DefaultGC(d,screen);quit=XInternAtom(d,"WM_DELETE_WINDOW",False);
    XSetWMProtocols(d,win,&quit,1);
    XSelectInput(d,win,ExposureMask|ButtonPressMask|ButtonReleaseMask|KeyPressMask);
    XMapWindow(d,win);
    if(argc>1){
        if(strlen(argv[1])>=sizeof filename)return 1;
        strcpy(filename,argv[1]);
    }else if(!choose())return 0;
    if(!load())return 1;
    double scale=fmin(1.,fmin(1050./W,650./H));
    dw=MAX(1,(int)(scale*W));dh=MAX(1,(int)(scale*H));ww=MAX(630,dw);
    line=XCreateImage(d,DefaultVisual(d,screen),24,ZPixmap,0,calloc(dw,4),dw,1,32,0);
    if(!line||!line->data||line->bits_per_pixel!=32)return 1;
    XResizeWindow(d,win,ww,dh+BAR);
    title("NitroShot | Editar PNG");redraw();
    for(;;){
        XEvent e;XNextEvent(d,&e);
        if(e.type==ClientMessage&&(Atom)e.xclient.data.l[0]==quit)break;
        if(e.type==Expose&&e.xexpose.count==0)redraw();
        int action=-1;
        if(e.type==KeyPress){
            KeySym k=XLookupKeysym(&e.xkey,0);
            if(k==XK_Escape)break;
            if(k==XK_z)action=4;
            if(k==XK_s)action=5;
        }
        if(e.type==ButtonPress&&e.xbutton.button==1){
            int x=e.xbutton.x,y=e.xbutton.y;
            if(y<BAR)action=x/104;
            else if(x<dw&&y<BAR+dh){
                drag=(Mark){tool,point(x,dw,W),point(y-BAR,dh,H),0,0};down=1;
            }
        }
        if(e.type==ButtonRelease&&down){
            down=0;drag.u=point(e.xbutton.x,dw,W);drag.v=point(e.xbutton.y-BAR,dh,H);
            if(count<1024)history[count++]=drag;else title("Limite de 1024 marcas");
            redraw();
        }
        if(action>=0&&action<4){tool=action;redraw();}
        if(action==4&&count){count--;redraw();}
        if(action==5)title(save()?outname:"Falha ao salvar copia");
    }
    return 0;
}
