"""Python reference port of the tempo-octave classifier (analysis-key-beat-gain.md 6.2, 7.1). classify(A,B,tempo,firstBeatSec) -> (f, keep)."""
import numpy as np, csv, sys, os
R=os.path.dirname(os.path.abspath(__file__))+'/../tempo-rbf-model.csv'
rows=list(csv.reader(open(R)))[1:]
def grab(sec,shape):
    d={}
    for r in rows:
        if r[0]==sec: d[(int(r[1]),int(r[2]) if r[2]!='' else 0)]=float(r[3])
    return d
W=np.zeros((11,16)); 
for r in rows:
    if r[0].startswith('W_11x16'): W[int(r[1]),int(r[2])]=float(r[3])
v1=np.zeros(16); v2=np.zeros(16); mean=np.zeros(11); std=np.zeros(11); alpha=np.zeros(289); sv=np.zeros((289,11)); gamma=None; bias=None
tm={}
for r in rows:
    s=r[0]
    if s.startswith('v1_'): v1[int(r[1])]=float(r[3])
    elif s.startswith('v2_'): v2[int(r[1])]=float(r[3])
    elif s.startswith('mean11'): mean[int(r[1])]=float(r[3])
    elif s.startswith('std11'): std[int(r[1])]=float(r[3])
    elif s.startswith('alpha'): alpha[int(r[1])]=float(r[3])
    elif s.startswith('sv_'): sv[int(r[1]),int(r[2])]=float(r[3])
    elif s=='gamma': gamma=float(r[3])
    elif s=='bias_b': bias=float(r[3])
    elif s.startswith('template_ones'): tm.setdefault(int(r[1]),[]).append((int(r[2]),r[3]))
if __name__=='__main__':
    print(gamma,bias,len(tm)); print([ (k,v[:3]) for k,v in list(tm.items())[:2]])

FPS=22050/256
T8=[]
for k in range(8):
    t=np.zeros((32,2))
    for (c,r) in tm[k]: t[int(r),c]=1.0
    t-=t.mean()   # sum/64
    T8.append(t)
def peakpick(x,thr=0.35,w=3):
    n=len(x); out=[]
    for i in range(n):
        lo=max(0,i-w); hi=min(n,i+w+1)
        win=x[lo:hi]
        if x[i]>=win.max() and (i==0 or x[i]!=x[i-1]) and x[i]>win.sum()/(5.0*w)+thr:
            out.append((float(x[i]),i))
    return out
def classify(A,B,tempo,firstBeat,order='ms'):
    start=int(np.floor(firstBeat*FPS+0.5))
    A=np.asarray(A,np.float32)[start:]; B=np.asarray(B,np.float32)[start:]
    period=60.0/tempo
    F=int(np.floor(period*344.53125+0.5)); NB=int(np.floor(len(A)/F))
    if NB<2: return None
    M=np.zeros((32,NB))
    for off,X in ((0,A),(16,B)):
        for v,p in peakpick(X):
            pf=float(p)
            if p!=0 and p!=len(X)-1:
                a=X[p-1];b0=X[p];c=X[p+1]; d=a-2*b0+c
                if abs(d)>1e-6: pf+= ((a-c)*0.5)/d
            s=int(np.floor(pf*(0.04643990844/period)+0.5)); bar=int(np.floor(s*0.0625)); row=s-16*bar
            if 0<=bar<NB and 0<=row<16: M[row+off,bar]=v
    N=NB//2
    if N<2: return None
    Fm=np.zeros((8,N))
    for b in range(N):
        P=np.zeros((32,2))
        P[:16,0]=M[:16,2*b]; P[16:,0]=M[:16,2*b+1]; P[:16,1]=M[16:,2*b]; P[16:,1]=M[16:,2*b+1]
        P2=np.concatenate([P,P],0)
        for k in range(8):
            best=-1e30
            for s in range(32):
                v=(T8[k]*P2[s:s+32]).sum()
                if v>best: best=v
            Fm[k,b]=best
    m=Fm.mean(1); sd=Fm.std(1,ddof=1)
    x=np.concatenate([m,sd]) if order=='ms' else np.concatenate([sd,m])
    x=(x-v1)/v2
    y=W@x; y=(y-mean)/std
    f=(alpha*np.exp(-gamma*((y[None,:]-sv)**2).sum(1))).sum()-bias
    return f,(f>0)
