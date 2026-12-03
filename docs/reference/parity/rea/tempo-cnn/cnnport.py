"""Python reference port of Traktor Pro 4 'ni::mir' beat-curve network (HV-012 part 3).
Plain 22050 Hz mono float audio in, curves A and B out (86.1328125 frames/s).
Static reverse-engineering result, NI blanket agreement. See analysis-key-beat-gain.md section 7.
"""
import numpy as np, os
W=os.path.dirname(os.path.abspath(__file__))+'/'
def ld(n): return np.fromfile(W+n+'.f32','<f4')
b1=ld('b1'); W1=ld('W1'); b2=ld('b2'); W2=ld('W2'); b3=ld('b3'); W3=ld('W3'); b4=ld('b4'); W4=ld('W4'); mu=ld('mu'); sd=ld('sd'); F=ld('F').reshape(986,40).T
K1=np.zeros((5,3,7),np.float32)
for k in range(5):
    for a in range(3):
        for b in range(7): K1[k,a,b]=W1[b*15+3*k+a]
K2=np.zeros((10,5,3,3),np.float32)
for o in range(10):
    for c in range(5):
        i=o*5+c
        for a in range(3):
            for b in range(3): K2[o,c,a,b]=W2[b*150+3*i+a]
W3m=W3.reshape(560,100).T; W4m=W4.reshape(100,4).T
def fastlog10(t):
    t=t.astype(np.float32); bits=t.view(np.uint32); e=((bits>>23)&0xff).astype(np.int32)-127
    m=((bits & np.uint32(0x007fffff)) | np.uint32(0x3f800000)).view(np.float32)-np.float32(1)
    return (((np.float32(1.34625)-m*np.float32(0.346247))*m+e.astype(np.float32))*np.float32(0.30103)).astype(np.float32)
def frames(x):
    N=2048; hop=256
    w=(0.54+0.46*np.cos(np.pi*(-1+2*np.arange(N)/(N-1)))).astype(np.float32)
    xp=np.concatenate([np.zeros(1024,np.float32),x.astype(np.float32)])
    nf=(len(x)-1024)//256+1
    idx=np.arange(N)[None,:]+hop*np.arange(nf)[:,None]
    S=np.abs(np.fft.rfft(xp[idx]*w,axis=1)).astype(np.float32)  # nf x 1025
    feat=np.concatenate([S[:,:40], S[:,39:]@F.T],axis=1)       # nf x 80
    return feat.T.astype(np.float32)   # 80 x nf
def pool3(m):
    r=(m.shape[0]//3)*3; return np.maximum(m[:r].reshape(-1,3,m.shape[1]).max(1),0)
def net(M0):
    nf=M0.shape[1]
    M=np.concatenate([np.zeros((80,7),np.float32),M0,np.zeros((80,7),np.float32)],axis=1)
    T=M.shape[1]
    mx=max(M.max(),1e-6); M=M/mx
    M=fastlog10(M*np.float32(1000.0)+np.float32(1.0))
    loud=M.sum(0)
    M=(M-mu[:,None])/sd[:,None]
    # conv1
    L1=[]
    for k in range(5):
        o=np.full((78,T-6),b1[k],np.float32)
        for a in range(3):
            for b in range(7): o+=K1[k,a,b]*M[a:a+78,b:b+T-6]
        L1.append(pool3(o))
    L1=np.stack(L1)  # 5 x 26 x T-6
    L2=[]
    for o_ in range(10):
        o=np.full((24,T-8),b2[o_],np.float32)
        for c in range(5):
            for a in range(3):
                for b in range(3): o+=K2[o_,c,a,b]*L1[c,a:a+24,b:b+T-8]
        L2.append(pool3(o))
    L2=np.stack(L2)  # 10 x 8 x T-8
    nout=T-8-7
    X=np.stack([L2[:,:,n:n+7].reshape(-1) for n in range(nout)],axis=1)  # 560 x nout; idx (ch*8+row)*7+j
    h=1/(1+np.exp(-(0.5*(W3m@X)+b3[:,None])))
    z=0.5*(W4m@h)+b4[:,None]
    z=z-z.max(0); p=np.exp(z); p/=p.sum(0)
    return p,loud
def post(p,loud,nf):
    A=np.maximum(p[1],p[3]); B=np.maximum(p[2],p[3])
    lw=loud/max(loud.max(),1e-6)
    B=B*lw[9:9+len(B)]
    k=0.54-0.46*np.cos(2*np.pi*np.arange(10)/9); k=(k/k.sum()).astype(np.float32)
    def same(x): return np.convolve(x,k,'full')[5:5+len(x)]
    A=same(A); B=same(B)
    A=A-A.mean(); B=B-B.mean()
    A=np.maximum(A,0); B=np.maximum(B,0)
    A=A/max(A.max(),1e-6); B=B/max(B.max(),1e-6)
    return A.astype(np.float32),B.astype(np.float32)
def AB(x22):
    M0=frames(x22); p,loud=net(M0); A,B=post(p,loud,M0.shape[1]); return A,B,p
